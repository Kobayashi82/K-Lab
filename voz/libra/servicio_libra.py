"""Libra, texto a voz en la gráfica, para todos los programas. Se le habla por K-Lab (8082).

    python servicio_libra.py --puerto 8084 --modelo <carpeta>

    POST /v1/audio/speech   {input, voice, response_format, speed} y, de Libra: {style, pace, lang, seed, temperature,
                            gap}. Con {stream: true}, el audio sale frase a frase.
    GET  /v1/audio/voices   voces, estilos, idiomas y etiquetas

Lo demás, en `comun.py`.
"""
import asyncio
import io
import json
import sys
import time
from dataclasses import replace
from pathlib import Path

import numpy as np
from aiohttp import web

sys.path.insert(0, str(Path(__file__).resolve().parent.parent))
from comun import Mal, Motor, log, servir  # noqa: E402

FORMATOS = {"wav": ("WAV", "PCM_16", "audio/wav"), "flac": ("FLAC", "PCM_16", "audio/flac"), "mp3": ("MP3", None, "audio/mpeg"), "opus": ("OGG", "OPUS", "audio/ogg")}
# Las voces de OpenAI, para los programas que solo conocen esas: la de siempre de Libra.
DE_OPENAI = {"alloy", "ash", "ballad", "cedar", "coral", "echo", "fable", "marin", "nova", "onyx", "sage", "shimmer", "verse"}
MAX_TEXTO = 20_000


class Libra(Motor):
    def cargar(self):
        if self.modelo is None:
            t = time.perf_counter()
            from libra_tts import LibraTTS
            tts = LibraTTS(self.carpeta)
            tts.synthesize("Hi there.", lang="en")  # deja lista la gráfica: la primera de verdad ya va rápida
            self.modelo = tts
            log.info("Libra cargada en %.1f s (%s)", time.perf_counter() - t, tts.backend_name)
        return self.modelo

    def soltar(self):
        import gc

        import torch
        self.modelo = None
        gc.collect()
        torch.cuda.empty_cache()

    def comprobar(self):
        """Sin cargarla en la gráfica, que puede estar ocupada: las piezas que usa el servicio, con el modelo de verdad."""
        import torch
        from libra_tts import LibraTTS  # noqa: F401
        from libra_tts import torch_backend  # noqa: F401
        from libra_tts.config import Config, model_dir
        from libra_tts.frontend import FrontEnd, language_runs
        from libra_tts.prompt import Tokenizer
        if not torch.cuda.is_available():
            raise RuntimeError("PyTorch no ve la gráfica")
        cfg = Config(model_dir(self.carpeta, "cuda"))
        frases = [f for i, t in language_runs("Hola, esto es una prueba. Y otra.") for f in FrontEnd(cfg, Tokenizer(cfg)).utterances(t, i)]
        if not frases or cfg.sampling is None:
            raise RuntimeError("Libra ya no parte el texto como antes")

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
        a = np.asarray(self.modelo.synthesize(d["input"], **o), np.float32).squeeze()
        log.info("%d letras, %.1f s de voz en %.2f s (%s)", len(d["input"]), len(a) / self.modelo.sample_rate, time.perf_counter() - t, o["voice"] or "la normal")
        return a, self.modelo.sample_rate

    def frases(self, d: dict) -> list[dict]:
        """Las frases en que Libra parte el texto, para decirlas y mandarlas de una en una."""
        from libra_tts.frontend import language_runs
        o = self.opciones(d)
        tramos = language_runs(d["input"]) if o["lang"] == "auto" else [(o["lang"], d["input"])]
        return [d | {"input": f, "lang": i, "seed": o["seed"] + n} for n, (i, f) in enumerate((i, f) for i, t in tramos for f in self.modelo.front.utterances(t, i))]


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


def rutas(app: web.Application, libra: Libra):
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
            a, sr = await libra.en_hilo(libra.decir, d)
            b, mime = await asyncio.to_thread(escribir_audio, a, sr, formato)
            return web.Response(body=b, content_type=mime, headers={"X-Sample-Rate": str(sr)})
        if formato not in ("pcm", "wav"):
            raise Mal("frase a frase (stream), solo pcm o wav")
        frases = await libra.en_hilo(libra.frases, d)
        r = None
        for i, f in enumerate(frases):
            a, sr = await libra.en_hilo(libra.decir, f)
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

    async def voces(_):
        c = json.loads((await asyncio.to_thread(open(f"{libra.carpeta}/config.json", encoding="utf-8").read)))
        return web.json_response({k: [x["name"] if isinstance(x, dict) else x for x in c.get(k, [])] for k in ("voices", "styles", "tags")} | {"languages": {k: v.get("name", k) for k, v in c.get("languages", {}).items()}, "sample_rate": c["sample_rate"]})

    app.router.add_post("/v1/audio/speech", hablar)
    app.router.add_get("/v1/audio/voices", voces)


if __name__ == "__main__":
    servir(__doc__, Libra, rutas)
