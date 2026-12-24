"""Lo que comparten los motores de voz de K-Lab (cada uno, un programa con su carpeta, su entorno y su proceso).

Cada uno atiende su parte de la API de audio de OpenAI y, además, lo que K-Lab necesita:

    POST /v1/audio/load   lo deja cargado
    GET  /estado          {"cargado": true | false}
    POST /descargar       suelta el modelo

El modelo se carga con la primera petición y va en su hilo: las peticiones, de una en una y en orden. Si quien pide se
va, lo suyo que estuviera en la cola no se hace.
"""
import argparse
import asyncio
import logging
from concurrent.futures import ThreadPoolExecutor

from aiohttp import web

log = logging.getLogger("voz")


class Mal(Exception):
    """Está mal pedido: 400."""


class Motor:
    """Un modelo. Quien hereda pone `cargar()` y `soltar()`, y guarda lo cargado en `modelo`."""

    def __init__(self, carpeta: str):
        self.carpeta, self.modelo = carpeta, None
        # CUDA, siempre en el mismo hilo.
        self.hilo = ThreadPoolExecutor(1)

    def cargar(self):
        raise NotImplementedError

    def soltar(self):
        self.modelo = None

    def comprobar(self):
        """Tras actualizar su librería: que sigue valiendo. Falla con una excepción."""
        self.cargar()

    def descargar(self) -> bool:
        if self.modelo is None:
            return False
        self.soltar()
        log.info("modelo descargado")
        return True

    async def en_hilo(self, f, *a):
        return await asyncio.get_running_loop().run_in_executor(self.hilo, f, *a)


def error(codigo: int, texto: str) -> web.Response:
    return web.json_response({"error": {"message": texto, "type": "voz", "code": codigo}}, status=codigo)


@web.middleware
async def errores(req: web.Request, handler):
    try:
        return await handler(req)
    except Mal as e:
        return error(400, str(e))
    except (ValueError, TypeError, KeyError) as e:
        # Un dato que no vale o un fallo del modelo por dentro: que quede de dónde ha salido.
        log.warning("%s: petición rechazada", req.path, exc_info=True)
        return error(400, f"{type(e).__name__}: {e}")
    except web.HTTPException:
        raise
    except Exception as e:
        log.exception("%s ha fallado", req.path)
        return error(500, f"{type(e).__name__}: {e}")


def crear_app(motor: Motor) -> web.Application:
    async def cargar(_):
        await motor.en_hilo(motor.cargar)
        return web.json_response({"cargado": True})

    async def estado(_):
        return web.json_response({"cargado": motor.modelo is not None})

    async def descargar(_):
        return web.json_response({"descargado": await motor.en_hilo(motor.descargar)})

    app = web.Application(middlewares=[errores], client_max_size=256 * 2**20)
    app.router.add_post("/v1/audio/load", cargar)
    app.router.add_get("/estado", estado)
    app.router.add_post("/descargar", descargar)
    return app


def servir(doc: str, clase: type[Motor], rutas):
    """`--puerto` y `--modelo`, y a escuchar solo en este PC. `rutas(app, motor)` añade lo propio."""
    p = argparse.ArgumentParser(description=doc, formatter_class=argparse.RawDescriptionHelpFormatter)
    p.add_argument("--puerto", type=int)
    p.add_argument("--modelo", required=True, help="la carpeta del modelo")
    p.add_argument("--comprobar", action="store_true", help="solo prueba que la librería y el modelo funcionan, y acaba")
    a = p.parse_args()
    if not a.comprobar and a.puerto is None:
        p.error("falta --puerto")
    logging.basicConfig(level=logging.INFO, format="%(asctime)s %(levelname)s %(message)s")
    logging.getLogger("aiohttp.access").setLevel(logging.WARNING)
    motor = clase(a.modelo)
    if a.comprobar:
        motor.comprobar()
        log.info("funciona")
        return
    app = crear_app(motor)
    rutas(app, motor)
    log.info("escuchando en 127.0.0.1:%d", a.puerto)
    web.run_app(app, host="127.0.0.1", port=a.puerto, print=None, handler_cancellation=True)
