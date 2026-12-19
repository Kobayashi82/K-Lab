"""ZONOS3 Mini, texto a voz en la gráfica, para todos los programas. Se le habla por K-Lab (8082), con `model: "zonos3"`.

    python servicio_zonos3.py --puerto 8092 --modelo <carpeta>

Arranca su servidor (zonos3.cpp, en `Voz\\ZONOS3`) y lo cierra al descargarlo. Clona voces: con `muestra`, la ruta de un
audio de este PC, o guardándola en `voices\\Tuyas` de la carpeta del modelo, y entonces se pide por su nombre. Lo demás, en
`habla.py` y `comun.py`.
"""
import ctypes
import io
import json
import os
import socket
import subprocess
import sys
import tempfile
import time
import urllib.error
import urllib.request
from ctypes import wintypes
from pathlib import Path

import numpy as np

sys.path.insert(0, str(Path(__file__).resolve().parent.parent))
from comun import Mal, log, servir  # noqa: E402
from habla import Habla, elegir_voz, rutas  # noqa: E402

MOTOR = Path(__file__).resolve().parents[3] / "Voz" / "ZONOS3"
BUILD = MOTOR / "servers" / "ggml" / "build-cuda"
CUDA = Path(os.environ.get("CUDA_PATH") or r"C:\Program Files\NVIDIA GPU Computing Toolkit\CUDA\v13.5") / "bin" / "x64"
IDIOMAS = {"es": "es", "en": "en_us"}
CARPETAS = {"es": "Spanish", "en": "English"}
TUYAS = "Tuyas"
SIN_VENTANA = subprocess.CREATE_NO_WINDOW


def muere_conmigo(p: subprocess.Popen):
    """Ata un proceso a este: si el servicio se cierra de golpe, su servidor no se queda con la gráfica."""
    class Basico(ctypes.Structure):
        _fields_ = [("a", ctypes.c_int64), ("b", ctypes.c_int64), ("LimitFlags", wintypes.DWORD), ("c", ctypes.c_size_t), ("d", ctypes.c_size_t), ("e", wintypes.DWORD), ("f", ctypes.c_size_t), ("g", wintypes.DWORD), ("h", wintypes.DWORD)]

    class Limites(ctypes.Structure):
        _fields_ = [("basico", Basico), ("io", ctypes.c_uint64 * 6), ("memoria", ctypes.c_size_t * 4)]

    k = ctypes.WinDLL("kernel32", use_last_error=True)
    k.CreateJobObjectW.restype = wintypes.HANDLE
    k.SetInformationJobObject.argtypes = [wintypes.HANDLE, ctypes.c_int, ctypes.c_void_p, wintypes.DWORD]
    k.AssignProcessToJobObject.argtypes = [wintypes.HANDLE, wintypes.HANDLE]
    trabajo = k.CreateJobObjectW(None, None)
    limites = Limites()
    limites.basico.LimitFlags = 0x2000  # al cerrarse el trabajo, se cierran los suyos
    if not (trabajo and k.SetInformationJobObject(trabajo, 9, ctypes.byref(limites), ctypes.sizeof(limites)) and k.AssignProcessToJobObject(trabajo, int(p._handle))):
        log.warning("no se ha podido atar el servidor a este proceso (error %d)", ctypes.get_last_error())
    # No se cierra: lo hace Windows cuando acaba este proceso.


class Zonos3(Habla):
    def __init__(self, carpeta: str):
        # Entera: su servidor trabaja desde otra carpeta.
        super().__init__(str(Path(carpeta).resolve()))
        self.puerto, self.ids, self.clonadas = 0, {}, {}

    # ---------- Las voces ----------

    def archivos(self, carpeta: str) -> dict[str, Path]:
        """Las de una carpeta: su nombre y la tabla de códigos de su voz (o el audio, si aún no se ha sacado)."""
        v = {}
        for f in sorted((Path(self.carpeta) / "voices" / carpeta).glob("*.wav")):
            v[f.stem.removeprefix("c_").split("_")[0].lower()] = f
        return v

    def de_idioma(self) -> dict[str, list[str]]:
        # Ximena, la primera en español.
        return {i: sorted(self.archivos(c), key=lambda v: v != "ximena") for i, c in CARPETAS.items()}

    def voces(self):
        d = self.de_idioma()
        return {"voices": [v for l in d.values() for v in l], "by_language": d, "cloned": list(self.archivos(TUYAS)), "sample_rate": 44100}

    def codigos(self, audio: Path) -> list:
        """Los de la voz de un audio. Los de las guardadas están al lado; los demás se sacan aparte, porque el servidor no
        cabe en la gráfica a la vez que lo que los saca."""
        clave = (str(audio), audio.stat().st_mtime)
        if clave not in self.clonadas:
            hechos = audio.with_suffix(".codes.npy")
            if hechos.is_file():
                self.clonadas[clave] = np.load(hechos).tolist()
                return self.clonadas[clave]
            self.soltar()
            with tempfile.TemporaryDirectory() as d:
                f = Path(d) / "voz.npy"
                m = Path(self.carpeta)
                t = time.perf_counter()
                r = subprocess.run([str(BUILD / "zac-encoder-cli.exe"), str(m / "zac-encoder.gguf"), str(m / "ssl-teacher.gguf"), "--audio", str(audio), str(f), "--gpu"], env=self.entorno(), cwd=BUILD.parent, creationflags=SIN_VENTANA, capture_output=True, text=True, errors="replace")
                if r.returncode or not f.is_file():
                    log.error("zac-encoder: %s", (r.stderr or r.stdout)[-1000:])
                    raise RuntimeError("no ha podido leer la voz de la muestra")
                self.clonadas[clave] = np.load(f).tolist()
                log.info("voz de la muestra leída en %.1f s", time.perf_counter() - t)
                if audio.parent.name == TUYAS:
                    hechos.write_bytes(f.read_bytes())
        return self.clonadas[clave]

    def que_voz(self, d: dict) -> dict:
        """Lo que se le pide al servidor para que hable con esa voz, y en qué idioma."""
        idioma = d.get("lang") or d.get("language") or None
        idioma = None if idioma == "auto" else idioma
        if idioma is not None and idioma not in IDIOMAS:
            raise Mal(f"no habla «{idioma}». Habla: {', '.join(IDIOMAS)}")
        muestra = d.get("muestra")
        if muestra and not Path(muestra).is_file():
            raise Mal("no existe el audio de la muestra")
        if muestra := muestra or self.archivos(TUYAS).get((d.get("voice") or "").lower()):
            return {"language": IDIOMAS[idioma or "es"], "speaker_reference_codes": self.codigos(Path(muestra)), "speaker_mode": "reference"}
        voz, suya = elegir_voz(d, self.de_idioma(), "ximena")
        self.cargar()
        return {"language": IDIOMAS[suya], "speaker_embedding_id": self.ids[voz]}

    # ---------- Su servidor ----------

    def entorno(self) -> dict:
        return {**os.environ, "PATH": os.pathsep.join([str(BUILD / "bin"), str(CUDA), os.environ["PATH"]])}

    def llamar(self, ruta: str, datos=None, espera: float = 600) -> bytes:
        r = urllib.request.Request(f"http://127.0.0.1:{self.puerto}{ruta}", json.dumps(datos).encode() if datos is not None else None, {"Content-Type": "application/json"})
        try:
            with urllib.request.urlopen(r, timeout=espera) as x:
                return x.read()
        except urllib.error.HTTPError as e:
            raise RuntimeError(e.read().decode(errors="replace")[:300]) from None

    def cargar(self):
        if self.modelo is not None and self.modelo.poll() is None:
            return self.modelo
        if self.modelo is not None:
            log.warning("su servidor se había cerrado (%s): se abre otra vez", self.modelo.returncode)
        self.modelo = None
        t = time.perf_counter()
        with socket.socket() as s:
            s.bind(("127.0.0.1", 0))
            self.puerto = s.getsockname()[1]
        m, laci = Path(self.carpeta), MOTOR / "assets" / "laci_heads"
        p = subprocess.Popen([str(BUILD / "zonos3-server.exe"), str(m / "backbone-ptq.gguf"), "--gpu", "--tts-default-voices-dir", str(m / "voices"), "--reference-idle-unload", "0", "--port", str(self.puerto),
                              "--laci-heads", f"en_us={laci / 'zonos3_mini_heads.json'}", "--laci-heads", f"es={laci / 'zonos3_mini_heads_es.json'}"], cwd=BUILD.parent, env=self.entorno(), creationflags=SIN_VENTANA)
        muere_conmigo(p)
        try:
            while True:
                try:
                    self.llamar("/v2/capabilities", espera=5)
                    break
                except OSError:
                    if p.poll() is not None:
                        raise RuntimeError("el servidor de ZONOS3 se ha cerrado al arrancar") from None
                    if time.perf_counter() - t > 180:
                        raise RuntimeError("el servidor de ZONOS3 no ha arrancado en 3 minutos") from None
                    time.sleep(0.1)
            self.ids = {str(v.get("original_name") or v.get("label")).lower().split("_")[0]: v["id"] for v in json.loads(self.llamar("/v2/speakers"))["speakers"]}
            self.modelo = p
            self.generar("Hola.", {"language": "es", "speaker_embedding_id": self.ids["ximena"]}, 0)  # deja lista la gráfica
        except BaseException:
            self.modelo = p
            self.soltar()
            raise
        log.info("ZONOS3 cargado en %.1f s", time.perf_counter() - t)
        return self.modelo

    def soltar(self):
        if self.modelo is not None:
            self.modelo.terminate()
            self.modelo.wait(20)
        self.modelo = None

    def generar(self, texto: str, voz: dict, semilla: int) -> tuple[np.ndarray, int]:
        import soundfile as sf
        b = self.llamar("/v2/generate", {"text": texto, "seed": semilla, "stream": False, "format": "wav", "decoder": "full_mr", "laci": True} | voz)
        a, sr = sf.read(io.BytesIO(b), dtype="float32", always_2d=True)
        return a.mean(1), sr

    def decir(self, d):
        # La voz, antes que el modelo: con la gráfica vacía.
        voz = self.que_voz(d)
        self.cargar()
        t = time.perf_counter()
        a, sr = self.generar(d["input"], voz, int(d.get("seed") or 0))
        log.info("%d letras, %.1f s de voz en %.2f s", len(d["input"]), len(a) / sr, time.perf_counter() - t)
        return a, sr

    def comprobar(self):
        """Sin cargarlo en la gráfica, que puede estar ocupada: que está todo y que sus programas arrancan."""
        faltan = [f for f in ("backbone-ptq.gguf", "zac.gguf", "zac-keep2.gguf", "zac-encoder.gguf", "ssl-teacher.gguf") if not (Path(self.carpeta) / f).is_file()]
        if faltan:
            raise RuntimeError(f"faltan {', '.join(faltan)}")
        # No tienen ayuda: con un modelo que no existe, dicen que no está. Si les faltara una DLL, no dirían nada.
        for exe, orden, dice in (("zonos3-server.exe", ["no-existe.gguf"], "no-existe.gguf"), ("zac-encoder-cli.exe", [], "usage:")):
            r = subprocess.run([str(BUILD / exe), *orden], env=self.entorno(), capture_output=True, text=True, errors="replace", timeout=60, creationflags=SIN_VENTANA)
            if dice not in r.stdout + r.stderr:
                raise RuntimeError(f"{exe} no arranca ({r.returncode})")


if __name__ == "__main__":
    servir(__doc__, Zonos3, rutas)
