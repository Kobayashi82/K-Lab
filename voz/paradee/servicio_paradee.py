"""Paradee, texto a voz en la CPU, muy pequeño y muy rápido, para todos los programas. Se le habla por K-Lab (8082), con
`model: "paradee"`.

    python servicio_paradee.py --puerto 8091 --modelo <carpeta del repo en la caché de Hugging Face>

El modelo es el que ya usa Echo. Cada voz es de un idioma. Lo demás, en `habla.py` y `comun.py`.
"""
import sys
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent))
from comun import Mal, log, servir  # noqa: E402
from habla import Habla, elegir_voz, rutas, velocidad  # noqa: E402

VERSION = "1.3"
# La primera letra dice el idioma: a, inglés de Estados Unidos; b, británico; e, español; f, francés; h, hindi.
VOCES = {"es": {"alex": "em_alex"}, "en": {"heart": "af_heart", "puck": "am_puck", "isabella": "bf_isabella", "fable": "bm_fable"}, "fr": {"siwis": "ff_siwis"}, "hi": {"alpha": "hf_alpha", "omega": "hm_omega"}}
DE_IDIOMA = {i: list(v) for i, v in VOCES.items()}


class Paradee(Habla):
    def cargar(self):
        if self.modelo is None:
            t = time.perf_counter()
            import paradee
            # Su versión, por la etiqueta que guarda la caché: así no pregunta a internet.
            carpeta = Path(self.carpeta)
            foto = carpeta / "snapshots" / (carpeta / "refs" / f"v{VERSION}").read_text().strip()
            self.modelo = paradee.Paradee(version=VERSION, model_path=str(foto / "onnx" / "paradee_int8.onnx"), config_path=str(foto / "config.json"))
            log.info("Paradee cargado en %.1f s", time.perf_counter() - t)
        return self.modelo

    def comprobar(self):
        a, sr = self.decir({"input": "Hola, esto es una prueba."})
        if len(a) < sr // 2:
            raise RuntimeError("no se oye nada")

    def decir(self, d):
        from paradee import SAMPLE_RATE
        voz, idioma = elegir_voz(d, DE_IDIOMA, "alex")
        ritmo = velocidad(d)
        self.cargar()
        t = time.perf_counter()
        a = self.modelo(d["input"], speed=ritmo, voice=VOCES[idioma][voz])
        if not len(a):
            raise Mal("no hay nada que decir")
        log.info("%d letras, %.1f s de voz en %.2f s (%s)", len(d["input"]), len(a) / SAMPLE_RATE, time.perf_counter() - t, voz)
        return a, SAMPLE_RATE

    def voces(self):
        return {"voices": [v for l in DE_IDIOMA.values() for v in l], "by_language": DE_IDIOMA, "sample_rate": 24000}


if __name__ == "__main__":
    servir(__doc__, Paradee, rutas)
