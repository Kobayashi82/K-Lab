"""Los modelos de decidir (System One) para el Sandbox de K-Lab: un documento y unas preguntas cerradas, y la probabilidad
de cada respuesta. Ninguno escribe texto.

    python servicio_decidir.py <puerto> <beveridge|laya> <carpeta del modelo> <grafica|cpu>

- Beveridge (Beveridge-Large-C): con su paquete, `bev-decisions`, que lo carga de la carpeta.
- Laya (laya-multilingual, laya-typed-decisions): con el código que trae su repo (`rl_agent_api.py`, en la carpeta de
  encima de la del modelo), sin el paquete `laya`, que trae otro motor con un modelo de lenguaje.

Habla con K-Lab por `voz/conector.py`: `/estado`, `/v1/audio/load` y `/v1/decide`.
"""
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "voz"))
from conector import servir  # noqa: E402

PUERTO, MOTOR, CARPETA, DONDE = int(sys.argv[1]), sys.argv[2], Path(sys.argv[3]), sys.argv[4]
modelo = None


def cargar(_d):
    global modelo
    import torch

    dispositivo = "cuda" if DONDE == "grafica" else "cpu"
    if dispositivo == "cuda" and not torch.cuda.is_available():
        raise RuntimeError("torch no ve la gráfica")
    if MOTOR == "beveridge":
        import bev

        modelo = bev.Bev(CARPETA, dispositivo)
    elif MOTOR == "laya":
        sys.path.insert(0, str(CARPETA.parent))
        from rl_agent_api import RLAgent

        modelo = RLAgent(str(CARPETA), dispositivo)
    else:
        raise RuntimeError(f"no conozco el motor {MOTOR}")


def opcion(o):
    return f"{o['clave']}: {o['descripcion']}" if o.get("descripcion") else o["clave"]


def a_beveridge(q):
    if q["tipo"] == "sino":
        return {"type": "noul", "instructions": q["texto"]}
    # Los niveles también como diccionario, de menos a más: así devuelve las probabilidades por su clave.
    return {"type": "choice" if q["tipo"] == "elegir" else "score", "instructions": q["texto"], "criteria": {o["clave"]: o.get("descripcion") or o["clave"] for o in q["opciones"]}}


def a_laya(q):
    if q["tipo"] == "sino":
        return {"type": "noul", "instructions": q["texto"]}
    if q["tipo"] == "elegir":
        return {"type": "choice", "instructions": q["texto"], "criteria": {o["clave"]: o.get("descripcion") or None for o in q["opciones"]}}
    return {"type": "score", "instructions": q["texto"], "criteria": [opcion(o) for o in q["opciones"]]}


def decidir(d):
    preguntas = d["preguntas"]
    nombres = [f"q{i + 1}" for i in range(len(preguntas))]
    respuestas = []
    if MOTOR == "beveridge":
        r = modelo.decide(d["documento"], {n: a_beveridge(q) for n, q in zip(nombres, preguntas)})
        for n, q in zip(nombres, preguntas):
            a = r[n]
            if q["tipo"] == "sino":
                respuestas.append([a["noul"], 1 - a["noul"]])
            else:
                respuestas.append([float(a["probabilities"][o["clave"]]) for o in q["opciones"]])
    else:
        r = modelo.system_one(d["documento"], {n: a_laya(q) for n, q in zip(nombres, preguntas)})["answers"]
        for n, q in zip(nombres, preguntas):
            a = r[n]
            if q["tipo"] == "sino":
                respuestas.append([a["noul"], 1 - a["noul"]])
            elif q["tipo"] == "elegir":
                respuestas.append([float(a["probabilities"][o["clave"]]) for o in q["opciones"]])
            else:
                respuestas.append([float(a["probabilities"][str(i)]) for i in range(len(q["opciones"]))])
    return {"respuestas": [{"probabilidades": p} for p in respuestas]}


servir(PUERTO, cargar, decidir=decidir)
