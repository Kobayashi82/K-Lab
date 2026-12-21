"""Para conectar con el Sandbox un motor de voz que se está probando. Solo usa lo que trae Python: vale con cualquier entorno.

    from conector import servir
    servir(puerto, cargar, hablar=...)       # o transcribir=... o componer=...

    cargar(d)        deja el modelo listo. `d` puede traer `muestra` (el audio de la voz que hay que clonar) y
                     `muestra_texto` (lo que dice)
    hablar(d)        devuelve un WAV. `d`: input, voice, lang, seed y, si hay que clonar, `muestra` y `muestra_texto`
    componer(d)      devuelve el WAV de una canción. `d`: input (el estilo), lyrics (vacía si es instrumental), duration,
                     lang y seed
    transcribir(audio, idioma)   devuelve el texto de un WAV
    decidir(d)       devuelve {"respuestas": [{"probabilidades": [...]}, ...]}, una por pregunta, en el orden de sus opciones
                     (en las de sí o no, primero sí). `d`: documento, preguntas ({tipo, texto, opciones}) e idioma

La API es la de los motores de K-Lab (`comun.py`), y `/v1/decide` para los modelos de decidir. Se llama a todo en el mismo
hilo, y de uno en uno.
"""
import json
import subprocess
import traceback
from email.parser import BytesParser
from email.policy import HTTP
from http.server import BaseHTTPRequestHandler, HTTPServer


def formulario(tipo: str, cuerpo: bytes) -> dict[str, bytes]:
    m = BytesParser(policy=HTTP).parsebytes(b"Content-Type: " + tipo.encode() + b"\r\n\r\n" + cuerpo)
    return {p.get_param("name", header="content-disposition"): p.get_payload(decode=True) for p in m.iter_parts()}


def a_wav(audio: bytes) -> bytes:
    """Cualquier audio, en WAV de 16 bits. Con ffmpeg."""
    r = subprocess.run(["ffmpeg", "-v", "error", "-i", "pipe:0", "-vn", "-c:a", "pcm_s16le", "-f", "wav", "-bitexact", "pipe:1"], input=audio, capture_output=True, creationflags=getattr(subprocess, "CREATE_NO_WINDOW", 0))
    if r.returncode or not r.stdout:
        raise RuntimeError("no se entiende el audio que ha hecho")
    return r.stdout


def servir(puerto: int, cargar, hablar=None, transcribir=None, componer=None, decidir=None):
    class Manejador(BaseHTTPRequestHandler):
        cargado = False

        def responder(self, codigo, cuerpo, tipo="application/json"):
            b = cuerpo if isinstance(cuerpo, bytes) else json.dumps(cuerpo).encode()
            self.send_response(codigo)
            self.send_header("Content-Type", tipo)
            self.send_header("Content-Length", str(len(b)))
            self.end_headers()
            self.wfile.write(b)

        def asegurar(self, d):
            if not Manejador.cargado:
                cargar(d)
                Manejador.cargado = True

        def do_GET(self):
            self.responder(200 if self.path == "/estado" else 404, {"cargado": Manejador.cargado})

        def do_POST(self):
            cuerpo = self.rfile.read(int(self.headers.get("Content-Length") or 0))
            try:
                if self.path == "/v1/audio/load":
                    self.asegurar(json.loads(cuerpo or b"{}"))
                    self.responder(200, {"cargado": True})
                elif hace := {"/v1/audio/speech": hablar, "/v1/audio/music": componer}.get(self.path):
                    d = json.loads(cuerpo)
                    self.asegurar(d)
                    self.responder(200, hace(d), "audio/wav")
                elif self.path == "/v1/decide" and decidir:
                    d = json.loads(cuerpo)
                    self.asegurar({})
                    self.responder(200, decidir(d))
                elif self.path == "/v1/audio/transcriptions" and transcribir:
                    f = formulario(self.headers["Content-Type"], cuerpo)
                    self.asegurar({})
                    self.responder(200, {"text": transcribir(f["file"], f.get("language", b"").decode() or None)})
                else:
                    self.responder(404, {"error": {"message": "no existe"}})
            except Exception as e:
                traceback.print_exc()
                self.responder(500, {"error": {"message": str(e) or type(e).__name__}})

        def log_message(self, *a):
            pass

    HTTPServer(("127.0.0.1", puerto), Manejador).serve_forever()
