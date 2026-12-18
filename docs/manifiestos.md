# Manifiestos de los programas

Cada programa es un archivo `programas\<id>.toml`. Para añadir uno se escribe su manifiesto: no hace falta tocar
código. K-Lab los lee al arrancar (y con «recargar»), y avisa en la tarjeta de lo que no cuadra: una carpeta o un
lanzador que no existen, una categoría desconocida o un programa sin forma de saber si está encendido. Un campo mal
escrito hace que el manifiesto entero no se lea, y el error sale arriba en la ventana.

```toml
nombre = "ACE Step"                      # obligatorio
categoria = "Audio"                      # obligatorio: Texto, Audio, Imagen, Voz, Motores o Servicios
propio = false                           # true para los proyectos del usuario
descripcion = "Música con ACE-Step 1.5 (Gradio)."
carpeta = '{raiz}\Audio\ACE Step'        # obligatorio. {raiz} = E:\K-Lab; también vale %VARIABLE%
web = "http://127.0.0.1:7860"            # si tiene web
icono = "Icon.ico"                       # su imagen (png, jpg, webp, svg, gif o ico), relativa a la carpeta
gpu = ["acestep"]                        # sus recursos en GPU Swap
notas = ["Para quien lo lea; K-Lab no las usa."]

# De dónde sale la versión instalada (opcional). Uno de estos:
version = { tipo = "git", ruta = "ACE Step" }                              # etiqueta, commit y fecha del repo
# version = { tipo = "exe", ruta = "x.exe", patron = 'version: (v\d+)' }    # lo que dice con --version
# version = { tipo = "paquete", nombre = "open-webui" }                    # un paquete de su entorno de Python
# version = { tipo = "enlace", ruta = 'terminal\current' }                 # el nombre de la carpeta a la que apunta (con `activo = 'x.json'`, la `version` de ese JSON si existe)

python = ['ACE Step\.venv']              # sus entornos de Python; un tramo puede ser * (runtime\*\venv)
modelos = ['{raiz}\Modelos\Audio\ACE Step']   # carpetas o archivos, o un repo de la caché de HF ("autor/modelo")
modelos_en = []                          # archivos suyos que nombran modelos (config.yaml): usa los que salgan
disco = [{ nombre = "Canciones", ruta = 'ACE Step\gradio_outputs' }]    # partes que se cuentan aparte al medir
configuracion = [{ nombre = ".env", ruta = 'ACE Step\.env' }]           # se ven y se editan en la ficha

# Dónde se mira si hay versión nueva (opcional). Uno de estos:
novedades = { tipo = "commits" }                                         # lo que le falta a su repo de GitHub
# novedades = { tipo = "github", repo = "autor/repo", archivos = ['win.*\.zip$'] }   # la última release con esos archivos
# novedades = { tipo = "pypi", paquete = "open-webui", repo = "open-webui/open-webui" }
# Con calma = 7 (github y commits) solo avisa si la más antigua que falta tiene ya 7 días: para los que publican a diario.
nodos = 'ComfyUI\custom_nodes'           # sus nodos, que se actualizan aparte (solo ComfyUI)
paquetes_sueltos = false                 # true: sus paquetes de Python se pueden subir de uno en uno
fijados = []                             # con lo anterior: los que no se tocan nunca (torch...)
requisitos = []                          # con lo anterior: sus requirements.txt

# Carpetas suyas que se abren a menudo (salida, entrada...), relativas a la suya o con {raiz}.
[[carpetas]]
nombre = "Canciones"
ruta = "Output"

# Formas de arrancarlo. Con varias, en K-Lab se elige cuál es la activa (sin arrancarlo) y «Arrancar» usa esa;
# si no se ha elegido ninguna, la primera.
[[arrancar]]
nombre = "Turbo (vLLM, rápido)"          # opcional
lanzador = "ACE Step - Start.vbs"        # relativo a la carpeta
argumentos = []                          # opcional

[[arrancar]]
nombre = "Turbo, poca VRAM"
lanzador = "ACE Step - Start (Low VRAM).vbs"

# Lo que de verdad ejecuta ese lanzador (opcional). Con ello, K-Lab lo arranca él mismo, sin ventana, y guarda su
# salida para enseñarla en la ficha («Consola»). El .vbs sigue siendo para arrancarlo a mano.
[arrancar.consola]
ejecutar = 'ACE Step\start_gradio_ui.bat'   # relativo a la carpeta: .exe, .bat, .cmd o .ps1
carpeta = 'ACE Step'                         # dónde se ejecuta (opcional; si no, la del programa)
argumentos = []                              # opcional
entorno = { ACESTEP_DIT = "acestep-v15-turbo", ACESTEP_LM_BACKEND = "pt" }   # las variables que pone el .vbs

[cerrar]
lanzador = "ACE Step - Close.vbs"

# Los registros que escribe el propio programa: se ven en vivo en la ficha, lo haya arrancado quien sea.
[[registros]]
nombre = "Servicio"
ruta = 'Output\logs\audio.log'

[actualizar]
lanzador = "ACE Step - Update.vbs"
consola = { ejecutar = "ACE Step - Update.ps1" }   # si el lanzador es un .vbs: el .ps1 que ejecuta K-Lab
copia = []                               # lo que se guarda antes: archivos, carpetas o *.dll (el commit, siempre)
en_marcha = false                        # true: se puede actualizar sin cerrarlo
aviso = "Lo que conviene saber antes."

# Los ajustes importantes, con formulario. patron: expresión regular con un grupo, el valor (se cambian todas las veces).
[[ajustes]]
en = 'ACE Step\.env'                     # la ruta de una de sus configuraciones
titulo = "Accesible desde la red"
patron = '(?m)^SERVER_NAME=(\S+)'
tipo = "si"                              # o "numero" (minimo, maximo, unidad) u "opciones" (opciones = [{ valor, texto }])
si = "0.0.0.0"
no = "127.0.0.1"

# Cómo se sabe si está encendido: algún puerto que responde o algún proceso que coincide.
[estado]
puertos = [7860]
procesos = [
  { exe = "python.exe", contiene = "acestep" },   # nombre del exe y texto de su línea de órdenes
  # { exe = "llama-server.exe", contiene = '{carpeta}\llama-server.exe' }   # {carpeta} = la del programa
]
```

## Lanzadores

K-Lab usa los lanzadores de cada programa, desde su carpeta (salvo con `consola`, ver abajo). Si un programa no tiene
lanzador para cerrarlo, «Cerrar» termina sus procesos.

| Tipo | Cómo se lanza |
|---|---|
| `.vbs` | `wscript.exe` (ya van sin ventana) |
| `.ps1` | PowerShell; con ventana si es «actualizar» (suelen pedir Enter al acabar), sin ella si no |
| `.bat`, `.cmd` | en su propia consola |
| `.exe` | tal cual |

### Consola

Los `.vbs` arrancan sin ventana y tiran la salida. Si la forma de arrancar tiene `consola`, K-Lab no usa el lanzador:
ejecuta esa orden sin ventana, con `PYTHONUNBUFFERED=1` y `PYTHONUTF8=1`, y con la salida y los errores a
`datos\consolas\<id>.log` (la de la vez anterior queda en `<id>.anterior.log`). Es un archivo, no una tubería: el programa
sigue aunque K-Lab se cierre, y al volver a abrirlo la consola sigue ahí. Lo que se arranca a mano con el `.vbs` no
pasa por la consola; sus `registros`, si los tiene, sí se ven.

Solo se pone `consola` cuando el lanzador tira la salida. Si el programa ya escribe su registro (ComfyUI, ACE Music,
Radio Slop...), basta con `registros`.

## Imagen

La que se elige en K-Lab (en la ficha, pulsando la imagen; se guarda en `datos\iconos`, fuera de git) manda sobre la
del manifiesto (`icono`), y esta sobre el icono de la carpeta (`desktop.ini`). Sin ninguna, el icono de su categoría.

## Estado

- **Puertos**: se mira si hay algo escuchando en ese puerto TCP (la tabla de Windows, al momento).
- **Procesos**: coincide si el ejecutable se llama `exe` (sin distinguir mayúsculas) y su línea de órdenes contiene
  `contiene`. Con solo `exe`, cualquier proceso con ese nombre; con solo `contiene`, cualquier proceso con ese texto.
- **Los procesos que lanza** también son suyos (los hijos, nietos...), salvo los que coinciden con otro programa: los
  `llama-server` que arranca Llama-Swap son de llama.cpp. Las consolas de Windows (`conhost.exe`) no cuentan.
- Encendido = algún puerto escucha o algún proceso coincide. Se enseñan sus procesos (agrupados por nombre), la CPU
  (en % de toda la CPU), la memoria, la VRAM y el uso de la gráfica (los contadores de Windows, como el
  Administrador de tareas) y desde cuándo está en marcha (el proceso más antiguo).

Un proceso que corre como administrador puede no dejar leer su línea de órdenes: en ese caso, mejor un puerto.

## Su web desde fuera de casa

No se escribe en el manifiesto. Desde fuera, K-Lab abre la web de cada programa en `<id>.<dirección de K-Lab>`
(`comfyui.lab.<dominio>`) y él mismo la pasa al puerto local del programa (`app/src/pasarela.rs`), con WebSockets.
Así esas webs quedan protegidas igual que K-Lab: con Authelia si su tarjeta de KobaNet lo tiene, y sin nada si no.
En KobaNet, la tarjeta de K-Lab tiene «Subdominios propios» (`*.lab`, certificados al vuelo) y el DNS tiene `*.lab`.
Solo pasa lo que tiene web en `127.0.0.1` o `localhost` en su manifiesto.

## Desde casa, por HTTPS

`home.<dominio>` y `*.home.<dominio>` están en el DNS público apuntando a la IP del PC en la red de casa: sin DNS
local y sin pasar por el VPS. K-Lab los sirve en el 443 (`app/src/casa.rs`) con el mismo router y la misma pasarela
que la web. El certificado (Let's Encrypt, reto DNS) lo pide y renueva el VPS con acme.sh y la API de Namecheap; K-Lab
lo trae por SSH (`ssh VPS cat klab-tls/…`) al arrancar y cada 6 horas, y lo cambia en caliente. KobaNet, desde casa,
enseña dentro la «dirección desde casa» de la tarjeta si es `https://` (`https://home.<dominio>/`). Chromium pide una
vez permiso de «red local» a la página de KobaNet.

## Actualizaciones

K-Lab ejecuta el actualizador (`.ps1`) sin ventana y sin nadie que conteste: un `Read-Host` sigue solo. La salida va a
`datos\consolas\<id>.actualizar.log`. Se da por fallida si acaba con un código distinto de 0 o escribe una línea que
empieza por `ERROR:`. Las copias (una por programa y una por nodo) están en `datos\copias\<id>`.
