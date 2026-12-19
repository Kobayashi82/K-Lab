"""Lo que comparten los motores que hablan (texto a voz), además de `comun.py`:

    POST /v1/audio/speech   {input, voice, response_format, speed} y lo propio de cada uno. Con {stream: true}, el audio
                            sale frase a frase.
    GET  /v1/audio/voices   las voces, y lo demás que se pueda elegir
"""
import asyncio
import io
import re
import struct

import numpy as np
from aiohttp import web
from comun import Mal, Motor

FORMATOS = {"wav": ("WAV", "PCM_16", "audio/wav"), "flac": ("FLAC", "PCM_16", "audio/flac"), "mp3": ("MP3", None, "audio/mpeg"), "opus": ("OGG", "OPUS", "audio/ogg")}
# Las voces de OpenAI, para los programas que solo conocen esas: la normal del motor.
DE_OPENAI = {"alloy", "ash", "ballad", "cedar", "coral", "echo", "fable", "marin", "nova", "onyx", "sage", "shimmer", "verse"}
MAX_TEXTO = 20_000


class Habla(Motor):
    """Quien hereda pone `decir` y `voces` y, si parte el texto a su manera, `frases`."""

    def decir(self, d: dict) -> tuple[np.ndarray, int]:
        """El audio, en coma flotante, y sus muestras por segundo."""
        raise NotImplementedError

    def voces(self) -> dict:
        raise NotImplementedError

    def frases(self, d: dict) -> list[dict]:
        """El texto en frases, para decirlas y mandarlas de una en una."""
        return [d | {"input": f} for f in re.split(r"(?<=[.!?…])\s+|\n+", d["input"]) if f.strip()]


def elegir_voz(d: dict, de_idioma: dict[str, list[str]], normal: str) -> tuple[str, str]:
    """(voz, idioma) de lo pedido, para los motores en que cada voz es de un idioma. Sin voz, la primera del idioma."""
    idioma = d.get("lang") or d.get("language") or None
    if idioma in ("auto", None):
        idioma = None
    elif idioma not in de_idioma:
        raise Mal(f"no habla «{idioma}». Habla: {', '.join(de_idioma)}")
    voz = (d.get("voice") or "").lower() or None
    suya = next((i for i, l in de_idioma.items() if voz in l), None)
    if voz and suya is None:
        if voz not in DE_OPENAI:
            raise Mal(f"no hay ninguna voz «{voz}». Hay: {', '.join(v for l in de_idioma.values() for v in l)}")
        voz = None
    if voz is None:
        voz = de_idioma[idioma][0] if idioma else normal
        suya = idioma or next(i for i, l in de_idioma.items() if normal in l)
    if idioma and suya != idioma:
        raise Mal(f"la voz «{voz}» no habla «{idioma}». Las que sí: {', '.join(de_idioma[idioma])}")
    return voz, suya


def velocidad(d: dict) -> float:
    v = float(d.get("speed") or 1)
    if not 0.5 <= v <= 2:
        raise Mal("speed: entre 0.5 y 2")
    return v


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
    return b"RIFF" + struct.pack("<I", 0xFFFFFFFF) + b"WAVEfmt " + struct.pack("<IHHIIHH", 16, 1, 1, sr, sr * 2, 2, 16) + b"data" + struct.pack("<I", 0xFFFFFFFF)


def rutas(app: web.Application, motor: Habla):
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
            a, sr = await motor.en_hilo(motor.decir, d)
            b, mime = await asyncio.to_thread(escribir_audio, a, sr, formato)
            return web.Response(body=b, content_type=mime, headers={"X-Sample-Rate": str(sr)})
        if formato not in ("pcm", "wav"):
            raise Mal("frase a frase (stream), solo pcm o wav")
        frases = await motor.en_hilo(motor.frases, d)
        r = None
        for f in frases:
            a, sr = await motor.en_hilo(motor.decir, f)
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
        return web.json_response(await asyncio.to_thread(motor.voces))

    app.router.add_post("/v1/audio/speech", hablar)
    app.router.add_get("/v1/audio/voices", voces)
