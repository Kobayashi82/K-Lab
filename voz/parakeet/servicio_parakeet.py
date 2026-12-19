"""Parakeet, voz a texto en la CPU, para todos los programas. Se le habla por K-Lab (8082).

    python servicio_parakeet.py --puerto 8087 --modelo <carpeta>

    POST /v1/audio/transcriptions   un archivo (file), response_format: json | text | verbose_json

Lo demás, en `comun.py`.
"""
import asyncio
import io
import shutil
import subprocess
import sys
import time
from pathlib import Path

import numpy as np
from aiohttp import web

sys.path.insert(0, str(Path(__file__).resolve().parent.parent))
from comun import Mal, Motor, log, servir  # noqa: E402

# De una vez, hasta este rato de audio: lo más largo se parte por donde hay silencio.
TROZO_S = 60


class Parakeet(Motor):
    def __init__(self, carpeta: str):
        super().__init__(carpeta)
        self.con_tiempos = None

    def cargar(self):
        if self.modelo is None:
            t = time.perf_counter()
            import onnx_asr
            self.modelo = onnx_asr.load_model("nemo-parakeet-tdt-0.6b-v3", self.carpeta, quantization="int8")
            self.con_tiempos = self.modelo.with_timestamps()
            self.modelo.recognize(np.zeros(16000, np.float32), sample_rate=16000)
            log.info("Parakeet cargado en %.1f s", time.perf_counter() - t)
        return self.modelo

    def soltar(self):
        self.modelo = self.con_tiempos = None

    def oir(self, audio: np.ndarray, sr: int, tiempos: bool) -> dict:
        self.cargar()
        t = time.perf_counter()
        textos, palabras = [], []
        for ini, trozo in trozos(audio, sr):
            if len(trozo) < sr // 50:
                continue
            if not tiempos:
                textos.append(self.modelo.recognize(trozo, sample_rate=sr))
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


def rutas(app: web.Application, parakeet: Parakeet):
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
        r = await parakeet.en_hilo(parakeet.oir, a, sr, tiempos or formato == "verbose_json")
        if formato == "text":
            return web.Response(text=r["text"])
        if formato == "json" and not tiempos:
            return web.json_response({"text": r["text"]})
        return web.json_response({"task": "transcribe"} | r)

    app.router.add_post("/v1/audio/transcriptions", oir)


if __name__ == "__main__":
    servir(__doc__, Parakeet, rutas)
