"""El servicio de voz de K-Lab: Libra (texto a voz, en la gráfica) y Parakeet v3 (voz a texto, en la CPU).

    python servicio_voz.py --puerto 8084 --libra <carpeta> --parakeet <carpeta>

Un solo proceso para todos los programas, que le hablan por K-Lab (8082), con la API de audio de OpenAI:

    POST /v1/audio/speech          {input, voice, response_format, speed} y, de Libra: {style, pace, lang, seed,
                                   temperature, gap}. Con {stream: true}, el audio sale frase a frase.
    POST /v1/audio/transcriptions  un archivo (file), response_format: json | text | verbose_json
    GET  /v1/audio/voices          voces, estilos, idiomas y etiquetas de Libra
    POST /v1/audio/load            {model: "libra" | "parakeet"}: lo deja cargado
    GET  /estado                   POST /descargar (Libra fuera de la gráfica)

Cada modelo se carga con la primera petición. Cada uno va en su hilo: las peticiones, de una en una y en orden. Si quien
pide se va, lo suyo que estuviera en la cola no se hace.
"""
import argparse
import asyncio
import io
import json
import logging
import shutil
import subprocess
import time
from concurrent.futures import ThreadPoolExecutor
from dataclasses import replace

import numpy as np
from aiohttp import web

log = logging.getLogger("voz")
FORMATOS = {"wav": ("WAV", "PCM_16", "audio/wav"), "flac": ("FLAC", "PCM_16", "audio/flac"), "mp3": ("MP3", None, "audio/mpeg"), "opus": ("OGG", "OPUS", "audio/ogg")}
# Las voces de OpenAI, para los programas que solo conocen esas: la de siempre de Libra.
DE_OPENAI = {"alloy", "ash", "ballad", "cedar", "coral", "echo", "fable", "marin", "nova", "onyx", "sage", "shimmer", "verse"}
MAX_TEXTO = 20_000
# Parakeet, de una vez, hasta este rato de audio: lo más largo se parte por donde hay silencio.
TROZO_S = 60


class Mal(Exception):
    """Está mal pedido: 400."""


class Libra:
    def __init__(self, carpeta: str):
        self.carpeta, self.tts = carpeta, None
        # CUDA, siempre en el mismo hilo.
        self.hilo = ThreadPoolExecutor(1, thread_name_prefix="libra")

    def cargar(self):
        if self.tts is None:
            t = time.perf_counter()
            from libra_tts import LibraTTS
            tts = LibraTTS(self.carpeta)
            tts.synthesize("Hi there.", lang="en")  # deja lista la gráfica: la primera de verdad ya va rápida
            self.tts = tts
            log.info("Libra cargada en %.1f s (%s)", time.perf_counter() - t, tts.backend_name)
        return self.tts

    def descargar(self):
        if self.tts is None:
            return False
        import gc

        import torch
        self.tts = None
        gc.collect()
        torch.cuda.empty_cache()
        log.info("Libra, fuera de la gráfica")
        return True

    def opciones(self, d: dict) -> dict:
        """Lo que se le pasa a Libra, comprobado."""
        tts = self.cargar()
        voz = d.get("voice") or None
        if isinstance(voz, str):
            voz = voz.lower()
        if voz is not None and voz not in tts.voices:
            if voz not in DE_OPENAI:
                raise Mal(f"no hay ninguna voz «{voz}». Hay: {', '.join(tts.voices)}")
            voz = None
        estilo = d.get("style") or None
        if estilo is not None and estilo not in tts.styles:
            raise Mal(f"no hay ningún estilo «{estilo}». Hay: {', '.join(tts.styles)}")
        idioma = d.get("lang") or d.get("language") or "auto"
        if idioma != "auto" and idioma not in tts.languages:
            raise Mal(f"no habla «{idioma}». Habla: {', '.join(tts.languages)}")
        ritmo = d.get("pace") or None
        if ritmo is None and d.get("speed") is not None:
            v = float(d["speed"])
            ritmo = "slow" if v < 0.9 else "fast" if v > 1.1 else None
        if ritmo not in (None, "slow", "fast"):
            raise Mal("pace: slow o fast")
        muestreo = replace(tts.cfg.sampling, temperature=float(d["temperature"])) if d.get("temperature") is not None else None
        return {"voice": voz, "lang": idioma, "style": estilo, "pace": ritmo, "seed": int(d.get("seed") or 0), "sampling": muestreo, "gap": float(d.get("gap", 0.3))}

    def decir(self, d: dict) -> tuple[np.ndarray, int]:
        o = self.opciones(d)
        t = time.perf_counter()
        a = np.asarray(self.tts.synthesize(d["input"], **o), np.float32).squeeze()
        log.info("%d letras, %.1f s de voz en %.2f s (%s)", len(d["input"]), len(a) / self.tts.sample_rate, time.perf_counter() - t, o["voice"] or "la normal")
        return a, self.tts.sample_rate

    def frases(self, d: dict) -> list[dict]:
        """Las frases en que Libra parte el texto, para decirlas y mandarlas de una en una."""
        from libra_tts.frontend import language_runs
        o = self.opciones(d)
        tramos = language_runs(d["input"]) if o["lang"] == "auto" else [(o["lang"], d["input"])]
        return [d | {"input": f, "lang": i, "seed": o["seed"] + n} for n, (i, f) in enumerate((i, f) for i, t in tramos for f in self.tts.front.utterances(t, i))]


class Parakeet:
    def __init__(self, carpeta: str):
        self.carpeta, self.asr, self.con_tiempos = carpeta, None, None
        self.hilo = ThreadPoolExecutor(1, thread_name_prefix="parakeet")

    def cargar(self):
        if self.asr is None:
            t = time.perf_counter()
            import onnx_asr
            self.asr = onnx_asr.load_model("nemo-parakeet-tdt-0.6b-v3", self.carpeta, quantization="int8")
            self.con_tiempos = self.asr.with_timestamps()
            self.asr.recognize(np.zeros(16000, np.float32), sample_rate=16000)
            log.info("Parakeet cargado en %.1f s", time.perf_counter() - t)
        return self.asr

    def oir(self, audio: np.ndarray, sr: int, tiempos: bool) -> dict:
        self.cargar()
        t = time.perf_counter()
        textos, palabras = [], []
        for ini, trozo in trozos(audio, sr):
            if len(trozo) < sr // 50:
                continue
            if not tiempos:
                textos.append(self.asr.recognize(trozo, sample_rate=sr))
                continue
            r = self.con_tiempos.recognize(trozo, sample_rate=sr)
            textos.append(r.text)
            fin = ini + len(trozo) / sr
            suyas = []
            for tok, s in zip(r.tokens, r.timestamps):
                if tok.startswith(" ") or not suyas:
                    suyas.append([tok.strip(), ini + float(s)])
                else:
                    suyas[-1][0] += tok
            for i, (p, s) in enumerate(suyas):
                palabras.append({"word": p, "start": round(s, 3), "end": round(suyas[i + 1][1] if i + 1 < len(suyas) else fin, 3)})
        dura = len(audio) / sr
        log.info("%.1f s de audio a texto en %.2f s", dura, time.perf_counter() - t)
        return {"text": " ".join(x.strip() for x in textos if x.strip()), "duration": round(dura, 3), "words": palabras}


def trozos(a: np.ndarray, sr: int):
    """(segundo en que empieza, audio). Lo largo se corta en lo más callado de los últimos 15 s de cada trozo."""
    i, tope, margen, n = 0, TROZO_S * sr, 15 * sr, sr // 10
    while len(a) - i > tope:
        zona = a[i + tope - margen:i + tope]
        e = np.abs(zona[:len(zona) // n * n]).reshape(-1, n).mean(1)
        corte = i + tope - margen + int(e.argmin()) * n + n // 2
        yield i / sr, a[i:corte]
        i = corte
    yield i / sr, a[i:]


def leer_audio(b: bytes) -> tuple[np.ndarray, int]:
    import soundfile as sf
    try:
        a, sr = sf.read(io.BytesIO(b), dtype="float32", always_2d=True)
        a = a.mean(1)
    except sf.LibsndfileError:
        # webm, m4a...: lo que graba un navegador.
        if not shutil.which("ffmpeg"):
            raise Mal("no se entiende ese audio (y no hay ffmpeg para convertirlo)") from None
        r = subprocess.run(["ffmpeg", "-v", "error", "-i", "pipe:0", "-f", "f32le", "-ac", "1", "-ar", "16000", "pipe:1"], input=b, capture_output=True, creationflags=getattr(subprocess, "CREATE_NO_WINDOW", 0))
        if r.returncode or not r.stdout:
            raise Mal("no se entiende ese audio") from None
        a, sr = np.frombuffer(r.stdout, np.float32), 16000
    if sr != 16000:
        # Parakeet admite estas; las demás, a 16 kHz.
        if sr not in (8000, 11025, 22050, 24000, 32000, 44100, 48000):
            import soxr
            a, sr = soxr.resample(a, sr, 16000), 16000
    return np.ascontiguousarray(a, np.float32), sr


def pcm16(a: np.ndarray) -> bytes:
    return (np.clip(a, -1, 1) * 32767).astype("<i2").tobytes()


def escribir_audio(a: np.ndarray, sr: int, formato: str) -> tuple[bytes, str]:
    if formato == "pcm":
        return pcm16(a), "audio/pcm"
    import soundfile as sf
    tipo, sub, mime = FORMATOS[formato]
    b = io.BytesIO()
    sf.write(b, np.clip(a, -1, 1), sr, format=tipo, subtype=sub)
    return b.getvalue(), mime


def cabecera_wav(sr: int) -> bytes:
    """La de un WAV del que aún no se sabe lo que dura."""
    import struct
    return b"RIFF" + struct.pack("<I", 0xFFFFFFFF) + b"WAVEfmt " + struct.pack("<IHHIIHH", 16, 1, 1, sr, sr * 2, 2, 16) + b"data" + struct.pack("<I", 0xFFFFFFFF)


def error(codigo: int, texto: str) -> web.Response:
    return web.json_response({"error": {"message": texto, "type": "voz", "code": codigo}}, status=codigo)


@web.middleware
async def errores(req: web.Request, handler):
    try:
        return await handler(req)
    except (Mal, ValueError, TypeError, KeyError) as e:
        return error(400, str(e))
    except web.HTTPException:
        raise
    except Exception as e:
        log.exception("%s ha fallado", req.path)
        return error(500, f"{type(e).__name__}: {e}")


def crear_app(libra: Libra, parakeet: Parakeet) -> web.Application:
    async def en(modelo, f, *a):
        return await asyncio.get_running_loop().run_in_executor(modelo.hilo, f, *a)

    async def hablar(req: web.Request):
        d = await req.json()
        texto = d.get("input") if isinstance(d, dict) else None
        if not isinstance(texto, str) or not texto.strip():
            raise Mal("falta el texto (input)")
        if len(texto) > MAX_TEXTO:
            raise Mal(f"el texto pasa de {MAX_TEXTO} letras")
        por_frases = d.get("stream") is True
        formato = d.get("response_format") or ("wav" if por_frases else "mp3")
        if formato != "pcm" and formato not in FORMATOS:
            raise Mal(f"formato no admitido: {formato}. Hay: pcm, {', '.join(FORMATOS)}")
        if not por_frases:
            a, sr = await en(libra, libra.decir, d)
            b, mime = await asyncio.to_thread(escribir_audio, a, sr, formato)
            return web.Response(body=b, content_type=mime, headers={"X-Sample-Rate": str(sr)})
        if formato not in ("pcm", "wav"):
            raise Mal("frase a frase (stream), solo pcm o wav")
        frases = await en(libra, libra.frases, d)
        r = None
        for i, f in enumerate(frases):
            a, sr = await en(libra, libra.decir, f)
            if r is None:
                r = web.StreamResponse(headers={"Content-Type": "audio/pcm" if formato == "pcm" else "audio/wav", "X-Sample-Rate": str(sr)})
                await r.prepare(req)
                if formato == "wav":
                    await r.write(cabecera_wav(sr))
            elif (hueco := float(d.get("gap", 0.3))) > 0:
                await r.write(bytes(int(hueco * sr) * 2))
            await r.write(pcm16(a))
        if r is None:
            raise Mal("no hay nada que decir")
        await r.write_eof()
        return r

    async def oir(req: web.Request):
        audio, formato, tiempos = None, "json", False
        async for p in await req.multipart():
            if p.name == "file":
                audio = await p.read()
            elif p.name == "response_format":
                formato = await p.text()
            elif p.name == "timestamp_granularities[]":
                tiempos = True
                await p.text()
            else:
                await p.read()
        if not audio:
            raise Mal("falta el audio (file)")
        if formato not in ("json", "text", "verbose_json"):
            raise Mal("response_format: json, text o verbose_json")
        a, sr = await asyncio.to_thread(leer_audio, bytes(audio))
        r = await en(parakeet, parakeet.oir, a, sr, tiempos or formato == "verbose_json")
        if formato == "text":
            return web.Response(text=r["text"])
        if formato == "json" and not tiempos:
            return web.json_response({"text": r["text"]})
        return web.json_response({"task": "transcribe"} | r)

    async def voces(_):
        c = json.loads((await asyncio.to_thread(open(f"{libra.carpeta}/config.json", encoding="utf-8").read)))
        return web.json_response({k: [x["name"] if isinstance(x, dict) else x for x in c.get(k, [])] for k in ("voices", "styles", "tags")} | {"languages": {k: v.get("name", k) for k, v in c.get("languages", {}).items()}, "sample_rate": c["sample_rate"]})

    async def cargar(req: web.Request):
        cual = (await req.json()).get("model")
        m = {"libra": libra, "parakeet": parakeet}.get(cual)
        if m is None:
            raise Mal("model: libra o parakeet")
        await en(m, m.cargar)
        return web.json_response({"cargado": cual})

    async def estado(_):
        return web.json_response({"libra": libra.tts is not None, "parakeet": parakeet.asr is not None})

    async def descargar(_):
        return web.json_response({"descargado": await en(libra, libra.descargar)})

    app = web.Application(middlewares=[errores], client_max_size=256 * 2**20)
    app.router.add_post("/v1/audio/speech", hablar)
    app.router.add_post("/v1/audio/transcriptions", oir)
    app.router.add_get("/v1/audio/voices", voces)
    app.router.add_post("/v1/audio/load", cargar)
    app.router.add_get("/estado", estado)
    app.router.add_post("/descargar", descargar)
    return app


def main():
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    p.add_argument("--puerto", type=int, default=8084)
    p.add_argument("--libra", required=True)
    p.add_argument("--parakeet", required=True)
    a = p.parse_args()
    logging.basicConfig(level=logging.INFO, format="%(asctime)s %(levelname)s %(message)s")
    logging.getLogger("aiohttp.access").setLevel(logging.WARNING)
    log.info("escuchando en 127.0.0.1:%d", a.puerto)
    web.run_app(crear_app(Libra(a.libra), Parakeet(a.parakeet)), host="127.0.0.1", port=a.puerto, print=None, handler_cancellation=True)


if __name__ == "__main__":
    main()
