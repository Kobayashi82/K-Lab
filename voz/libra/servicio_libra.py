"""Libra, texto a voz en la gráfica, para todos los programas. Se le habla por K-Lab (8082).

    python servicio_libra.py --puerto 8084 --modelo <carpeta>

    POST /v1/audio/speech   además de lo común: {style, pace, lang, seed, temperature, gap}
    GET  /v1/audio/voices   voces, estilos, idiomas y etiquetas

Lo demás, en `habla.py` y `comun.py`.
"""
import json
import sys
import time
from dataclasses import replace
from pathlib import Path

import numpy as np

sys.path.insert(0, str(Path(__file__).resolve().parent.parent))
from comun import Mal, log, servir  # noqa: E402
from habla import DE_OPENAI, Habla, rutas  # noqa: E402


class Libra(Habla):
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

    def decir(self, d):
        o = self.opciones(d)
        t = time.perf_counter()
        a = np.asarray(self.modelo.synthesize(d["input"], **o), np.float32).squeeze()
        log.info("%d letras, %.1f s de voz en %.2f s (%s)", len(d["input"]), len(a) / self.modelo.sample_rate, time.perf_counter() - t, o["voice"] or "la normal")
        return a, self.modelo.sample_rate

    def frases(self, d):
        """Las frases en que Libra parte el texto."""
        from libra_tts.frontend import language_runs
        o = self.opciones(d)
        tramos = language_runs(d["input"]) if o["lang"] == "auto" else [(o["lang"], d["input"])]
        return [d | {"input": f, "lang": i, "seed": o["seed"] + n} for n, (i, f) in enumerate((i, f) for i, t in tramos for f in self.modelo.front.utterances(t, i))]

    def voces(self):
        c = json.loads(Path(self.carpeta, "config.json").read_text(encoding="utf-8"))
        return {k: [x["name"] if isinstance(x, dict) else x for x in c.get(k, [])] for k in ("voices", "styles", "tags")} | {"languages": {k: v.get("name", k) for k, v in c.get("languages", {}).items()}, "sample_rate": c["sample_rate"]}


if __name__ == "__main__":
    servir(__doc__, Libra, rutas)
