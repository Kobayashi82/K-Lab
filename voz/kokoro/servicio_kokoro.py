"""Kokoro, texto a voz en la CPU, para todos los programas. Se le habla por K-Lab (8082), con `model: "kokoro"`.

    python servicio_kokoro.py --puerto 8090 --modelo <carpeta>

Cada voz es de un idioma. El japonés y el chino piden más programas: no están. Lo demás, en `habla.py` y `comun.py`.
"""
import json
import re
import sys
import time
from pathlib import Path

import numpy as np

sys.path.insert(0, str(Path(__file__).resolve().parent.parent))
from comun import Mal, log, servir  # noqa: E402
from habla import Habla, elegir_voz, rutas, velocidad  # noqa: E402

HZ, TOPE = 24000, 510
# La primera letra del archivo de cada voz dice su idioma.
IDIOMAS = {"e": "es", "a": "en", "b": "en", "f": "fr", "i": "it", "p": "pt", "h": "hi"}
ESPEAK = {"e": "es", "f": "fr-fr", "h": "hi", "i": "it", "p": "pt-br"}


class Kokoro(Habla):
    def __init__(self, carpeta: str):
        super().__init__(carpeta)
        self.vocabulario, self.lectores = {}, {}
        # El nombre de cada voz y su archivo. El que se repite en otro idioma lo lleva detrás, menos en español.
        self.archivos, self.de_idioma = {}, {}
        for f in sorted((Path(carpeta) / "voices").glob("??_*.bin"), key=lambda f: (f.stem[0] != "e", f.stem)):
            if idioma := IDIOMAS.get(f.stem[0]):
                nombre = f.stem[3:]
                nombre = nombre if nombre not in self.archivos else f"{nombre} ({idioma})"
                self.archivos[nombre] = f
                self.de_idioma.setdefault(idioma, []).append(nombre)

    def cargar(self):
        if self.modelo is None:
            t = time.perf_counter()
            import onnxruntime as ort
            carpeta = Path(self.carpeta)
            self.vocabulario = json.loads((carpeta / "tokenizer.json").read_text(encoding="utf-8"))["model"]["vocab"]
            self.modelo = ort.InferenceSession(str(carpeta / "model.onnx"), providers=["CPUExecutionProvider"])
            log.info("Kokoro cargado en %.1f s", time.perf_counter() - t)
        return self.modelo

    def comprobar(self):
        if len(self.decir({"input": "Hola, esto es una prueba."})[0]) < HZ // 2:
            raise RuntimeError("no se oye nada")

    def lector(self, letra: str):
        """Lo que convierte un texto en sonidos: el de Kokoro para el inglés y eSpeak para los demás."""
        if letra not in self.lectores:
            from misaki import en, espeak
            if letra in "ab":
                self.lectores[letra] = en.G2P(trf=False, british=letra == "b", fallback=espeak.EspeakFallback(british=letra == "b"), unk="")
            else:
                self.lectores[letra] = espeak.EspeakG2P(language=ESPEAK[letra])
        return self.lectores[letra]

    def trozos(self, texto: str, letra: str):
        """Los sonidos, frase a frase; la que no cabe, partida por un espacio."""
        for frase in re.split(r"(?<=[.!?…])\s+|\n+", texto.strip()):
            s = "".join(c for c in (self.lector(letra)(frase)[0] or "") if c in self.vocabulario) if frase.strip() else ""
            while s:
                corte = len(s) if len(s) <= TOPE else max(s.rfind(" ", 0, TOPE), 0) or TOPE
                yield s[:corte]
                s = s[corte:].lstrip()

    def decir(self, d):
        voz, _ = elegir_voz(d, self.de_idioma, "dora")
        ritmo = np.full(1, velocidad(d), np.float32)
        self.cargar()
        t, f = time.perf_counter(), self.archivos[voz]
        estilos = np.fromfile(f, np.float32).reshape(-1, 1, 256)
        audio = []
        for s in self.trozos(d["input"], f.stem[0]):
            n = [self.vocabulario[c] for c in s]
            audio.append(self.modelo.run(None, {"input_ids": np.array([[0, *n, 0]], np.int64), "style": estilos[len(n) - 1], "speed": ritmo})[0].reshape(-1))
        if not audio:
            raise Mal("no hay nada que decir")
        a = np.concatenate(audio)
        log.info("%d letras, %.1f s de voz en %.2f s (%s)", len(d["input"]), len(a) / HZ, time.perf_counter() - t, voz)
        return a, HZ

    def voces(self):
        return {"voices": list(self.archivos), "by_language": self.de_idioma, "sample_rate": HZ}


if __name__ == "__main__":
    servir(__doc__, Kokoro, rutas)
