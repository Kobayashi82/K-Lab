# Manifiestos de los programas

Cada programa es un archivo `programas\<id>.toml`. Para añadir uno se escribe su manifiesto: no hace falta tocar
código. K-Lab los lee al arrancar (y con «recargar»), y avisa en la tarjeta de lo que no cuadra: una carpeta o un
lanzador que no existen, una categoría desconocida o un programa sin forma de saber si está encendido. Un campo mal
escrito hace que el manifiesto entero no se lea, y el error sale arriba en la ventana.

```toml
nombre = "ACE Step"                      # obligatorio
categoria = "Audio"                      # obligatorio: Texto, Audio, Imagen, Voz o Motores
propio = false                           # true para los proyectos del usuario
descripcion = "Música con ACE-Step 1.5 (Gradio)."
carpeta = '{raiz}\Audio\ACE Step'        # obligatorio. {raiz} = E:\K-Lab; también vale %VARIABLE%
web = "http://127.0.0.1:7860"            # si tiene web
icono = "Icon.ico"                       # su imagen (png, jpg, webp, svg, gif o ico), relativa a la carpeta
gpu = ["acestep"]                        # sus recursos en los turnos de la gráfica
suelta = "comfyui"                       # el recurso que se descarga para dejar libre la gráfica sin cerrarlo (sin él, se cierra)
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
# novedades = { tipo = "texto", url = "https://...", patron = 'version = "(.+)"', repo = "autor/repo" }   # una versión escrita en un archivo
# Con calma = 7 (github y commits) solo avisa si la más antigua que falta tiene ya 7 días: para los que publican a diario.
nodos = 'ComfyUI\custom_nodes'           # sus nodos, que se actualizan aparte (solo ComfyUI)
paquetes_sueltos = false                 # true: sus paquetes de Python se pueden subir de uno en uno
fijados = []                             # con lo anterior: los que no se tocan nunca (torch...)
requisitos = []                          # con lo anterior: sus requirements.txt
opcionales = []                          # los que piden esas listas y no hacen falta: no se avisa si no están

# Carpetas suyas que se abren a menudo (salida, entrada...), relativas a la suya o con {raiz}.
[[carpetas]]
nombre = "Canciones"
ruta = "Output"

# Formas de arrancarlo. Con varias, en K-Lab se elige cuál es la activa (sin arrancarlo) y «Arrancar» usa esa;
# si no se ha elegido ninguna, la primera.
[[arrancar]]
nombre = "Turbo (vLLM, rápido)"          # opcional

# Lo normal: el programa y sus argumentos. K-Lab lo arranca él mismo, sin ventana, y guarda su salida para enseñarla en
# la ficha («Consola»).
[arrancar.consola]
ejecutar = 'ACE Step\start_gradio_ui.bat'   # relativo a la carpeta: .exe, .bat, .cmd o .ps1
carpeta = 'ACE Step'                         # dónde se ejecuta (opcional; si no, la del programa)
argumentos = []                              # opcional
entorno = { ACESTEP_DIT = "acestep-v15-turbo", ACESTEP_LM_BACKEND = "pt" }   # las variables que necesita

[[arrancar]]
nombre = "Con su lanzador"                 # o un lanzador suyo: .ps1, .bat, .exe o .vbs
lanzador = "Algo.ps1"                    # relativo a la carpeta
argumentos = []                          # opcional

[cerrar]
lanzador = "ACE Step - Close.ps1"

# Los registros que escribe el propio programa: se ven en vivo en la ficha, lo haya arrancado quien sea.
[[registros]]
nombre = "Servicio"
ruta = 'Output\logs\audio.log'

[actualizar]
lanzador = "ACE Step - Update.ps1"       # siempre un .ps1
copia = []                               # lo que se guarda antes: archivos, carpetas o *.dll (el commit, siempre)
en_marcha = false                        # true: se puede actualizar sin cerrarlo
aviso = "Lo que conviene saber antes."

# Con qué se prueba su modelo cuando se cambia por uno nuevo (opcional): acaba en 0 si funciona. Sin esto, lo prueba el
# usuario.
[comprobar]
ejecutar = '.venv\Scripts\python.exe'
argumentos = ["servicio.py", "--comprobar"]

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

## Pasarela de los modelos de lenguaje

Solo en el motor (Llama-Swap). K-Lab escucha en `puerto`, donde llaman los programas, y lo pasa a `motor`. Si el motor
está cerrado, lo arranca al llegar una petición a `/v1/...`.

```toml
[pasarela]
puerto = 8082
motor = 8083
# El recurso de la gráfica de cada modelo: el primero cuyo nombre lleve `modelo`. Sin `recurso`, sin turno.
# Con `cpu = true` va en la CPU: ni pide turno ni cuenta como algo cargado en la gráfica.
turnos = [{ modelo = "code64k" }, { modelo = "qwen4", recurso = "qwen4" }, { modelo = "traductor", cpu = true }, { recurso = "bonsai" }]
```

Un modelo que puede ir en la CPU o en la gráfica está dos veces en el `config.yaml`, con dos nombres (`traductor` y
`traductor-gpu`): quien lo pide elige. El nombre es un alias, así que se cambia de modelo sin tocar los programas. Los de la
CPU van en el grupo `cpu` de `routing`, para no echar al que esté en la gráfica.

En la ficha de Llama-Swap se ven los modelos del `config.yaml`, se cambia su contexto y cuándo se descargan, y se añade uno del
disco (`core/src/llamaswap.rs`). Solo se toca el trozo de ese modelo, y no se guarda si Llama-Swap no lo da por bueno (`-validate`).

## Motores de voz

Cada motor es un programa (`libra.toml`, `parakeet.toml`, `kokoro.toml`, `paradee.toml`, `zonos3.toml`), con su carpeta, su entorno y su proceso. Lo que llega a
`/v1/audio/` por el puerto de la pasarela va al que diga `model` (el id del programa) y, si no dice ninguno, al `normal`
de los que hablan o de los que oyen. Salen en `/v1/models` detrás de los de Llama-Swap, con
`owned_by: "k-lab"` y lo que entra y sale de cada uno. Se arranca solo con la primera petición y se
cierra tras un rato sin uso (Ajustes, «Sin usar»). Con `recurso`, pide turno de la gráfica;
sin él (en la CPU), no.

```toml
[voz]
hace = "hablar"   # o "oir"
motor = 8084
recurso = "voz"
normal = true
voces = ["nina", "jon"]   # las que se comparan en el Sandbox; si cada una es de un idioma: { es = ["ana"], en = ["tom"] }
idiomas = ["es", "en"]   # los que sabe; sin ellos, se prueba con cualquiera
clona = true             # si puede hablar con la voz de una muestra
pide_idioma = true       # si hay que decirle el idioma, porque no lo reconoce
mib = 7000               # la VRAM que pide en una prueba del Sandbox
```

Para añadir otro: su carpeta en `voz/` (lo común, en `voz/comun.py` y, si habla, en `voz/habla.py`), su manifiesto y, si usa la gráfica, su recurso en
`core/src/turnos.rs`.

### Los de música

`conectores/<nombre>/motor.toml`, con el mismo formato que un candidato y `hace = "componer"`: conectan con el Sandbox los programas
de música que ya están instalados. Reciben en `/v1/audio/music` el estilo (`input`), la letra (`lyrics`, vacía si es
instrumental), `duration`, `lang` y `seed`, y devuelven un WAV.

### Los de decidir

Modelos «System One» (Beveridge, Laya): un documento y unas preguntas cerradas (sí o no, una de varias opciones, un nivel) y
la probabilidad de cada respuesta, sin escribir texto. Son candidatos con `hace = "decidir"`, y su servicio es
`decidir/servicio_decidir.py` (`<puerto> <beveridge|laya> <carpeta del modelo> <grafica|cpu>`), con su propio entorno
(`decidir/.venv`, `uv sync`). Reciben en `POST /v1/decide` el `documento`, las `preguntas` (`tipo`: `sino`, `elegir` o
`nivel`; `texto`; `opciones`, cada una con `clave` y `descripcion`) y el `idioma`, y devuelven
`{"respuestas": [{"probabilidades": [...]}]}`, una por pregunta y en el orden de sus opciones (en las de sí o no, primero sí).
En esas pruebas entran también los modelos de lenguaje, que responden en JSON con la forma obligada, para compararlos.

```toml
nombre = "Beveridge-Large-C"
hace = "decidir"
idiomas = ["en"]                 # los que entiende; sin ellos, cualquiera
va_en = ["cpu", "grafica"]
mib = 2500
modelos = ['{raiz}\Modelos\Texto\Decisiones\Beveridge-Large-C']

[consola]
ejecutar = '{raiz}\K-Lab\decidir\.venv\Scripts\python.exe'
argumentos = ['{raiz}\K-Lab\decidir\servicio_decidir.py', "{puerto}", "beveridge", '{raiz}\Modelos\Texto\Decisiones\Beveridge-Large-C', "{donde}"]
```

### Un candidato, solo para el Sandbox

Para comparar un motor antes de instalarlo basta con `Sandbox\Candidatos\<nombre>\motor.toml`: sale en «Probar modelos» y solo
se abre mientras dura la prueba. Tiene que hablar como los demás: `GET /estado`, `POST /v1/audio/load` y
`/v1/audio/speech` (devuelve un WAV de 16 bits o de 32 en coma flotante) o `/v1/audio/transcriptions`. De eso se encarga
`voz/conector.py`, que solo usa lo que trae Python: hay que escribirle `cargar` y `hablar` o `transcribir`. Al clonar, los dos
primeros reciben `muestra`, la ruta del audio (WAV de 44,1 kHz), y `muestra_texto`, lo que dice, si se sabe.

```toml
nombre = "Otro"
hace = "hablar"                  # o "oir"
voces = ["ana", "luis"]
idiomas = ["es"]
clona = true
va_en = ["grafica", "cpu"]       # dónde puede ir, y primero el suyo; sin ponerlo, en la CPU. En la gráfica, con turno
mib = 4000                       # la VRAM que ocupa
modelos = ['modelo.gguf']        # sus archivos, para medirlo en frío, y los repos que deja en la caché ("autor/modelo")

[consola]                        # como la de los programas; {puerto} es obligatorio, y {donde} (grafica o cpu) si puede ir en los dos sitios
ejecutar = '.venv\Scripts\python.exe'
argumentos = ["conecta.py", "{puerto}", "{donde}"]
```

## Lanzadores

K-Lab no depende de los `.vbs`: son para abrir un programa a mano, sin K-Lab. Arranca con `consola` y cierra y actualiza
con los `.ps1`. Solo los usan aún ACE Music (arranca dos cosas y espera) y los proyectos propios, que se cambian en sus
fases. Si un programa no tiene con qué cerrarlo, «Cerrar» termina sus procesos.

| Tipo | Cómo se lanza |
|---|---|
| `.vbs` | `wscript.exe` (ya van sin ventana) |
| `.ps1` | PowerShell; con ventana si es «actualizar» (suelen pedir Enter al acabar), sin ella si no |
| `.bat`, `.cmd` | en su propia consola |
| `.exe` | tal cual |

### Consola

Con `consola`, K-Lab ejecuta esa orden sin ventana, con `PYTHONUNBUFFERED=1` y `PYTHONUTF8=1`, y con la salida y los errores a
`datos\consolas\<id>.log` (la de la vez anterior queda en `<id>.anterior.log`). Es un archivo, no una tubería: el programa
sigue aunque K-Lab se cierre, y al volver a abrirlo la consola sigue ahí. Lo que se arranca a mano con el `.vbs` no
pasa por la consola; sus `registros`, si los tiene, sí se ven.

Los registros que escribe el propio programa (ComfyUI, ACE Music, Radio Slop...) van en `registros` y se ven al lado.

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
lo trae por SSH (`ssh VPS cat klab-tls/…`) al arrancar y cada 6 horas (cada 10 minutos si no ha podido), y lo cambia en caliente.
Si le quedan menos de 14 días, sale en los avisos. KobaNet, desde casa,
enseña dentro la «dirección desde casa» de la tarjeta si es `https://` (`https://home.<dominio>/`). Chromium pide una
vez permiso de «red local» a la página de KobaNet.

## Actualizaciones

K-Lab ejecuta el actualizador (`.ps1`) sin ventana y sin nadie que conteste: un `Read-Host` sigue solo. La salida va a
`datos\consolas\<id>.actualizar.log`. Se da por fallida si acaba con un código distinto de 0 o escribe una línea que
empieza por `ERROR:`. Si en `copia` está `uv.lock`, volver atrás es recuperarlo y hacer `uv sync`. Las copias (una por programa y una por nodo) están en `datos\copias\<id>`.

Lo que no se puede comprobar sale en el Resumen en cuanto la dirección no vale (404, repositorio borrado, la versión no
aparece) o, si es cosa de la conexión, cuando lleva más de un día. Mientras, vale lo último que se supo. La dirección se
cambia en `novedades` del manifiesto y, si la lleva, en su `.ps1`.

## Modelos

`datos\origenes.json` dice de qué página salió cada modelo, con su commit y su suma. Una vez al día K-Lab mira si esa página
ha cambiado y, si han cambiado los archivos que hay aquí (los pesos y lo que los acompaña: `config.json`, el
vocabulario...), lo enseña en el Resumen y en Modelos con lo que hay que bajar. Si solo cambia el texto de la página, no
dice nada.

Al actualizar, la descarga va a `Modelos\Descargas` (si se corta o se para, sigue donde estaba) y se comprueba su suma.
Luego se cierran los programas que usan el modelo, los archivos de ahora pasan a `Modelos\Anteriores`, se ponen los nuevos y
se prueban con `[comprobar]` del manifiesto. Si la prueba falla, vuelven los de antes. Si no, los de antes se quedan hasta que
el usuario dice que el nuevo funciona (se borran) o que no (vuelven).

No se actualizan desde K-Lab, solo se avisa: lo que está en la caché de Hugging Face (lo baja su programa), lo que
Strata tiene preparado aparte, lo que en su página tiene ahora otro nombre, y un modelo distinto que parece sustituir a uno de
aquí (mismo nombre con un número de versión mayor y un tamaño parecido; en Civitai, una versión posterior para el mismo
modelo base).

### Modelos nuevos

En ese mismo repaso se apuntan los modelos que no estén en `origenes.json` (los que llevan al menos diez minutos sin
cambiar): se busca su suma en Civitai, su nombre en Hugging Face y los datos que deja LoRA Manager. Solo vale si la suma
coincide; si la página la esconde, el mismo nombre con el mismo tamaño exacto. Lo que no aparece sale como «no se sabe de
dónde salió», para pegar el enlace, y se vuelve a buscar cada semana.

«Descargar modelo» (en Modelos) enseña lo que hay en un enlace de Hugging Face o de Civitai, con el tamaño de cada
variante, y lo deja en la carpeta que se elija, ya apuntado. Baja solo pesos y archivos de configuración, nunca código. Una
descarga a medias se guarda en `Modelos\Descargas` aunque se cierre K-Lab, hasta que se sigue o se quita.

## Cuentas

La clave de Hugging Face se guarda en `HF_HOME\token`, donde la leen sus herramientas. Las de GitHub y Civitai, en
`datos\cuentas.json`, cifradas por Windows para el usuario. La interfaz las puede poner y quitar, pero nunca las lee, y cada
una solo se manda a su web.
