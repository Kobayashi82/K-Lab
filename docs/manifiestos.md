# Manifiestos de los programas

Cada programa es un archivo `programas\<id>.toml`. Para añadir uno se escribe su manifiesto: no hace falta tocar
código. K-Lab los lee al arrancar (y con «recargar»), y avisa en la tarjeta de lo que no cuadra: una carpeta o un
lanzador que no existen, una categoría desconocida o un programa sin forma de saber si está encendido. Un campo mal
escrito hace que el manifiesto entero no se lea, y el error sale arriba en la ventana.

```toml
nombre = "ACE Step"                      # obligatorio
categoria = "Audio"                      # obligatorio: Texto, Audio, Imagen, Voz, Proyectos o Motores
propio = false                           # true para los proyectos del usuario
descripcion = "Música con ACE-Step 1.5 (Gradio)."
carpeta = '{raiz}\Audio\ACE Step'        # obligatorio. {raiz} = E:\K-Lab; también vale %VARIABLE%
web = "http://127.0.0.1:7860"            # si tiene web
icono = "Icon.ico"                       # su imagen (png, jpg, webp, svg, gif o ico), relativa a la carpeta
gpu = ["acestep"]                        # sus recursos en GPU Swap
notas = ["Para quien lo lea; K-Lab no las usa."]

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

[cerrar]
lanzador = "ACE Step - Close.vbs"

[actualizar]
lanzador = "ACE Step - Update.vbs"

# Cómo se sabe si está encendido: algún puerto que responde o algún proceso que coincide.
[estado]
puertos = [7860]
procesos = [
  { exe = "python.exe", contiene = "acestep" },   # nombre del exe y texto de su línea de órdenes
  # { exe = "llama-server.exe", contiene = '{carpeta}\llama-server.exe' }   # {carpeta} = la del programa
]
```

## Lanzadores

K-Lab no arranca nada por su cuenta: usa los lanzadores de cada programa, desde su carpeta.

| Tipo | Cómo se lanza |
|---|---|
| `.vbs` | `wscript.exe` (ya van sin ventana) |
| `.ps1` | PowerShell; con ventana si es «actualizar» (suelen pedir Enter al acabar), sin ella si no |
| `.bat`, `.cmd` | en su propia consola |
| `.exe` | tal cual |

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

