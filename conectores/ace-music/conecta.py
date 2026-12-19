"""Conecta ACE Music con el Sandbox de K-Lab. python conecta.py <puerto> <carpeta del programa>"""
import json
import os
import shutil
import socket
import subprocess
import sys
import tempfile
import time
import urllib.error
import urllib.request
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "voz"))
from conector import a_wav, servir  # noqa: E402

PROGRAMA = Path(sys.argv[2])
# Siempre la misma, y se vacía al empezar: si se corta una prueba, no se quedan canciones a medias.
TALLER = Path(tempfile.gettempdir()) / "klab-sandbox-ace-music"
with socket.socket() as s:
    s.bind(("127.0.0.1", 0))
    PUERTO = s.getsockname()[1]


def llamar(ruta, datos=None, espera=60):
    r = urllib.request.Request(f"http://127.0.0.1:{PUERTO}{ruta}", json.dumps(datos).encode() if datos is not None else None, {"Content-Type": "application/json"})
    try:
        with urllib.request.urlopen(r, timeout=espera) as x:
            return x.read()
    except urllib.error.HTTPError as e:
        raise RuntimeError(e.read().decode(errors="replace")[:300]) from None


def cargar(d):
    shutil.rmtree(TALLER, ignore_errors=True)
    (TALLER / "canciones").mkdir(parents=True, exist_ok=True)
    p = subprocess.Popen([str(PROGRAMA / "acemusic.exe"), "serve", "--port", str(PUERTO), "--models", str(PROGRAMA / "models"), "--out", str(TALLER / "canciones")],
                         env={**os.environ, "ACEMUSIC_RUNTIME_DIR": str(PROGRAMA / "runtime"), "XDG_CONFIG_HOME": str(TALLER / "config")}, stdin=subprocess.DEVNULL, creationflags=subprocess.CREATE_NO_WINDOW)
    while True:
        if p.poll() is not None:
            raise RuntimeError("ACE Music se ha cerrado al arrancar")
        try:
            estado = json.loads(llamar("/api/info", espera=5))["readiness"]
        except (OSError, RuntimeError, KeyError):
            estado = ""
        if estado == "failed":
            raise RuntimeError("ACE Music no ha podido cargar sus modelos")
        if estado == "ready":
            return
        time.sleep(0.3)


def componer(d):
    letra = (d.get("lyrics") or "").strip()
    estilo = d["input"] if letra or "instrumental" in d["input"].lower() else f"instrumental, {d['input']}"
    # Con partitura (melodía y acordes) antes de la música, como la usa el usuario; lo instrumental, sin ella.
    s = json.loads(llamar("/api/sessions", {"caption": estilo, "lyrics": letra, "duration": float(d["duration"]), "abc": bool(letra), "seed": int(d.get("seed") or 0)}))
    while (estado := json.loads(llamar(f"/api/sessions/{s['id']}"))["status"]) not in ("complete", "stopped", "failed", "paused"):
        time.sleep(0.2)
    if estado != "complete":
        raise RuntimeError(f"no ha acabado la canción ({estado})")
    return a_wav(llamar(f"/api/sessions/{s['id']}/flac", espera=180))


servir(int(sys.argv[1]), cargar, componer=componer)
