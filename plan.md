# K-Lab: plan

> Este documento es el plan. Cuando empiece el código, el diseño vivo pasará a `docs/` y aquí solo quedarán las fases
> y su estado.
>
> **Estado (2026-12-24):** fases 0 a 9 hechas; K-Lab se usa a diario. El 24 se revisó el programa entero (registro propio, copia
> diaria de sus datos, archivos que se reponen, avisos de K-Lab y quién puede entrar: `docs/por-dentro.md`). Quedan los horarios de
> la gráfica (5.4), que no se han hecho, y las compilaciones optimizadas, que el usuario dejó para el final.

## La idea

Un solo programa para administrar todo lo de IA que hay en el PC: los programas de otros (ACE Music, ACE Step,
ComfyUI, Open WebUI, Llama-Swap, Llama-CPP, Strata...) y los propios (Echo, Radio Slop, Anyone). Desde él se ve qué
hay instalado, qué versión es, qué ocupa, si está encendido, y se abre, se cierra, se actualiza y se configura.

Además **centraliza**: es la única puerta para los modelos de lenguaje y de voz que usan los demás programas, reparte
la gráfica (absorbe GPU Swap), guarda todos los modelos ordenados en un solo sitio y tiene un Sandbox para
comparar modelos nuevos con los instalados.

Todo pasa a vivir en **`E:\K-Lab`**: el programa y lo que administra. Lo de `E:\ProjectAI` se va trasladando
programa a programa, a mano y empezando ya, y al final `ProjectAI` desaparece.

Piezas:

1. **Gestor**: el catálogo de programas, con una ficha completa de cada uno.
2. **Pasarelas**: una API compatible con la de OpenAI para LLM (`/v1/chat/completions`, `/v1/models`) y otra para
   voz (`/v1/audio/speech`, `/v1/audio/transcriptions`). Los programas piden a K-Lab, y K-Lab elige el motor, pide
   turno de gráfica y carga el modelo.
3. **Gráfica**: los turnos de la VRAM, las preferencias y lo que ocupa cada cosa. Es GPU Swap, absorbido.
4. **Modelos**: todos en `E:\K-Lab\Modelos`, ordenados; K-Lab apunta cada programa allí (variables, configuración o
   enlaces) y sabe qué modelo usa cada uno.
5. **Sandbox**: modelos candidatos, pruebas y comparaciones.

## Estructura de `E:\K-Lab`

Una carpeta por categoría y, dentro, una por programa. **Las categorías del catálogo son las mismas carpetas.**

```
E:\K-Lab\
  K-Lab\              el programa (este repo): código, manifiestos, plan
  Audio\              ACE Music, ACE Step, Radio Slop (en la fase 4)
  Imagen\             ComfyUI, Unlimited SVG
  Texto\              Open WebUI, y Echo y Anyone (en la fase 4): los programas que hablan con los modelos
  Motores\            Llama-Swap, Llama-CPP, Llama-CPP (Bonsai), Strata (con su motor): lo que carga los modelos de lenguaje
  Voz\                los motores de TTS y STT del servicio de voz
  Modelos\            todos los modelos, por categoría (ver abajo)
  Cache\              lo que se rehace solo y se puede vaciar sin perder nada (ver abajo)
  Sandbox\            Candidatos (uno por carpeta, aislado) y Resultados (las salidas de las comparaciones)
```

Reglas:

- **Sin acentos ni eñes en las carpetas de K-Lab**: algunas librerías de IA en Windows fallan con rutas que no son
  ASCII. Los espacios sí valen, como ya pasa en `ProjectAI`.
- **Cada carpeta lleva el icono de su categoría**, el mismo de la interfaz. Los `.ico` salen de `scripts\iconos.mjs` y
  K-Lab los pone y los revisa (lista `carpetas` de `entorno.json`).
- **El repo solo tiene el programa.** Lo trasladado va al lado, nunca dentro.
- **Nombres con mayúscula inicial** para las carpetas de K-Lab. Las de cada programa conservan su nombre de siempre.
- **La salida de cada programa sigue dentro de su carpeta** (`Output`).
- En el catálogo, además de la categoría, cada programa lleva la marca **propio** o **de terceros**.
- **Nada desperdigado por otras unidades ni por `AppData`**: si un programa guarda motor, modelos o datos grandes
  fuera, se le lleva a `K-Lab` con su variable o su opción (Strata: `STRATA_COMPONENTS_DIR`, hoy en
  `%LOCALAPPDATA%\Strata`). Lo pequeño de configuración por usuario (unos KB en `%APPDATA%`) puede quedarse.

### Modelos

```
E:\K-Lab\Modelos\
  Texto\          los .gguf de Llama-Swap (lo de LLM\Models), con los packs de Strata
  Voz\            Libra, Parakeet v3, embeddinggemma...
  Audio\          ACE Music, ACE Step
  Imagen\         los de ComfyUI (con su estructura: checkpoints, loras...) y Unlimited SVG
  HuggingFace\    la caché (HF_HOME): solo lo que bajan los programas por su cuenta
```

- **Los modelos que bajamos nosotros (o K-Lab) van siempre a su carpeta ordenada**, con `--local-dir`, nunca a la
  caché de Hugging Face.
- La caché solo recoge lo que un programa baja por su cuenta con la librería de Hugging Face (Open WebUI, Echo...).
  Es una bandeja de entrada: K-Lab enseña qué hay, qué ocupa y quién lo usa, y permite **ordenarlo**: lo pasa a
  `Modelos\<categoría>` y configura el programa con esa ruta, si el programa lo admite. Lo que no lo admita se queda
  en la caché.
- Cada programa se apunta a su carpeta con lo que ofrezca: variable (`HF_HOME`), argumento (`--models` de ACE Music),
  archivo (`config.yaml` de Llama-Swap) o, si no hay otra forma, un junction. ComfyUI usa
  `--models-directory` (muchos nodos no ven `extra_model_paths.yaml`).
  En el manifiesto de cada programa consta qué modelos usa.
- Borrar un programa ya no borra sus modelos: K-Lab avisa de los modelos que no usa nadie.

### Cache

`E:\K-Lab\Cache\<programa>`: lo que cada programa guarda para ir más rápido y puede volver a crear. Regla: **vaciar
`Cache` nunca pierde nada**, solo tiempo. K-Lab enseña lo que ocupa cada una y permite vaciarla.

- **Strata** (`Cache\Strata`): las conversaciones que vuelca de la RAM al disco (hasta 32 GB). Se le indica con
  `--conversation-spill-dir` en sus perfiles; sin ella las crea junto a la carpeta `packs`.
- Más adelante, las cachés de compilación (triton, torchinductor) y otras por el estilo.
- La caché de Hugging Face **no** va aquí: guarda modelos que se usan, va en `Modelos\HuggingFace`.

Mismo disco que el resto (E:, NVMe): el volcado de Strata pide un SSD, y moverlo a otro disco no aporta nada.

## Cómo se traslada un programa

Se **mueve** (dentro de E: es instantáneo; copiar duplicaría cientos de GB), con una red de seguridad:

1. **Repasar lo que apunta a él**: su apartado en `docs/inventario.md`.
2. **Cerrarlo** y comprobar en GPU Swap que no tiene turno.
3. **Moverlo** a su sitio en `K-Lab` (y sus modelos a `Modelos`) y **dejar en la ruta vieja un junction** a la
   nueva: todo lo que aún apunte a `ProjectAI` sigue funcionando.
4. **Arreglar lo de dentro**: junctions con ruta absoluta, configuraciones, venvs (los de uv con `uv sync`).
5. **Actualizar las referencias** de fuera (otros programas, K-Desktop, variables de entorno, arranque con Windows).
   En los repos de otros proyectos, con commit y su memoria al día. Antes de editar, copia.
6. **Comprobar** que arranca, responde y que lo que depende de él sigue funcionando.
7. **Quitar el junction** de la ruta vieja. Si algo falla, se ve en ese momento y se vuelve a poner.
8. Apuntar en `entorno.json` los junctions, variables y ajustes creados, y marcarlo como trasladado en el inventario.

Orden (decisión del usuario, 2026-12-18): **primero la pila de LLM** (y ACE, que se hizo a la vez), luego **el
programa**, y después ComfyUI y Unlimited SVG, de uno en uno. GPU Swap no se traslada: se absorbe en la fase 5.

**Los proyectos propios (Echo, Radio Slop, Anyone y K-Fitness) no se tocan hasta que lo básico de K-Lab esté hecho**
(decisión del usuario, 2026-12-18). Mientras, lo que ellos usan de `ProjectAI` (`Llama-Swap.vbs`, `llama-server.exe`,
el modelo traductor, ACE Music, ACE Step, Bonsai, GPU Swap) sigue funcionando por el junction de la ruta vieja, que
se queda hasta entonces. Se cambian de una vez en las fases 4 y 6, cuando dejan de lanzar Llama-Swap y la voz ellos
mismos, y entonces se trasladan: Echo y Anyone a `Texto`, Radio Slop a `Audio`. En el catálogo ya salen ahí.

## Principios

- **K-Lab no modifica los programas por su cuenta.** Usa sus propios lanzadores (`Start.vbs`, `Update.ps1`...). Cuando
  el lanzador tira la salida, ejecuta lo mismo que él y la guarda para enseñarla (`consola` en el manifiesto); los
  `.vbs` siguen para arrancar a mano.
- **Cada programa se describe en un manifiesto** (un archivo pequeño por programa): carpeta, cómo se arranca, se
  cierra y se actualiza, puertos, web, de dónde sale la versión, qué modelos usa, su configuración y su recurso de
  GPU. Para añadir un programa nuevo se escribe un manifiesto, no código.
- **Tipos de programa con su adaptador** (los de `docs/inventario.md`): cada adaptador sabe sacar la versión, las
  dependencias y el estado de su tipo.
- **Nada se rompe para los programas que ya existen.** Las pasarelas escuchan donde escuchan hoy los servicios (el
  8082 de Llama-Swap) y la API del 8095 de GPU Swap se mantiene: Echo, Radio Slop, Anyone, K-Fitness y Open WebUI no
  notan el cambio hasta que se decida cambiarlos.
- **Las descargas se avisan.** Antes de actualizar o bajar un modelo se enseña el tamaño en GB (cuota de unos 800 GB
  al mes). Al actualizar se mantiene la misma variante (cuantización, formato).
- **Antes de actualizar, copia.** Cada actualización guarda lo necesario para volver atrás.
- **Antes de borrar, confirmar.** Nada se borra sin que el usuario lo confirme.
- **Las claves no van al repo.** Los tokens (Hugging Face, GitHub, Civitai) van al Administrador de credenciales de
  Windows, o donde los lea cada herramienta (`HF_HOME\token`).
- **Se usa desde fuera.** La web se abre desde la LAN, el VPS y KobaNet, con el mismo control que la ventana del PC
  (decisión del usuario, 2026-12-18): las órdenes van por POST en JSON y solo ejecutan lo que dicen los manifiestos.

## Arquitectura

```
            ┌──────────────────── K-Lab.exe (Tauri: núcleo en Rust) ──────────────────────┐
            │ catálogo + manifiestos │ estado y salud │ actualizaciones │ modelos │ cuentas │
            │ pasarela LLM (8082) │ pasarela de voz │ gráfica (GPU Swap, 8095) │ pruebas    │
            └──────┬─────────────────────────┬──────────────────────────┬────────────────┘
                   │ API HTTP + SSE          │ OpenAI (LLM y voz)       │ API 8095 (compatible)
      ┌────────────┴────────────┐   Open WebUI, Echo, Radio Slop,   Echo, Radio Slop, Anyone, K-Fitness
      │ Ventana (WebView2) y    │   Anyone, K-Fitness                     │
      │ web en la LAN, el VPS   │            │                            │
      │ y KobaNet               │   Llama-Swap (otro puerto) → Llama-CPP, Strata; motores de voz
      └─────────────────────────┘
```

Se hace **como K-Fitness** (decisión del usuario, 2026-12-18): un solo exe, mismo tipo de proyecto, y lo que ya
está resuelto allí se copia.

- **Núcleo en Rust (Tauri 2)**: catálogo, estado, acciones, actualizaciones, pasarelas, gráfica y pruebas. Sirve la
  API y la web en la LAN. Arranca con Windows con `--oculto` (solo el icono de la bandeja).
- **Interfaz en React + TypeScript (Vite)**. La misma en la ventana y en la web, con el mismo control: un panel
  lateral con las categorías, un resumen con lo que está en marcha y la gráfica, y la ficha de cada programa.
- **Pasarela de LLM**: K-Lab escucha en el **8082** y Llama-Swap pasa a otro puerto interno. Junta los modelos en
  `/v1/models`, reenvía cada petición (con streaming) al motor que la sirve y, antes de cargar un modelo, pide turno
  de gráfica él mismo. Los programas dejan de pedir turno para el LLM.
- **Pasarela de voz**: un solo proceso de TTS (Libra) y STT (Parakeet v3) compartido, en vez de una copia por
  programa. Con streaming de audio, porque Echo habla en tiempo real. K-Desktop no pasa por aquí: sus modelos son de
  CPU.
- **La web de cada programa, dentro de la ventana**: con varias vistas de Tauri 2 (aún experimental) o, si falla,
  una ventana de K-Lab por programa.
- **De K-Fitness se aprovecha**: bandeja, arranque con Windows que sigue al exe, servir la web en la LAN, ventanas
  WebView2 (todas con los mismos `BROWSER_ARGS`), el cliente de GPU Swap en Rust y la forma de compilar
  (`npm run tauri build`, cerrando antes el exe).

## Fases

Cada fase termina con algo que ya se puede usar. «Hecho cuando» es la prueba de que la fase está cerrada.

### Fase 0: inventario y decisiones

- 0.1 y 0.2 Inventario, referencias y tamaños: **hecho**, en `docs/inventario.md`.
- 0.3 Decisiones: **tomadas** (tabla de abajo).
- 0.4 Crear las carpetas de categoría de `E:\K-Lab`: **hecho**.

### Fase 1: primeros traslados a mano

- 1.1 **Hecho (2026-12-18).** Pila de LLM a `Texto` y `Modelos\Texto` (Llama-Swap, Llama-CPP, Llama-CPP (Bonsai),
  Strata con su motor, Open WebUI; caché de Hugging Face a `Modelos\HuggingFace`; volcado de Strata a `Cache\Strata`).
  Ollama quitado.
- 1.1b **Hecho (2026-12-18, tarde).** Los motores (Llama-Swap, Llama-CPP, Bonsai, Strata) de `Texto` a `Motores`.
- 1.2 **Hecho (2026-12-18).** ACE Step y ACE Music a `Audio`, con sus modelos en `Modelos\Audio`.
- 1.3 `entorno.json`: todo lo que se crea fuera de los programas (junctions, variables, ajustes de otros programas,
  reglas del cortafuegos), apuntado para poder rehacerlo. **Hecho.** (Hasta que existió el programa lo revisaba
  `scripts\entorno.ps1`; ahora lo hace K-Lab y el script se quitó.)

Aquí se para el traslado (decisión del usuario, 2026-12-18): **primero el programa** (fase 2) y después lo que queda,
de uno en uno (fase 2b).

### Fase 2: núcleo y catálogo

- 2.1 Formato del manifiesto, con ejemplos reales (ACE Music, ComfyUI, Echo), y un manifiesto por programa.
- 2.2 Proyecto Tauri 2 + React con la estructura de K-Fitness (`app/` en Rust, `ui/` en React). El núcleo carga los
  manifiestos y los valida.
- 2.3 Estado de cada programa: encendido o apagado (puerto, proceso, salud), desde cuándo y sus PIDs.
- 2.4 Acciones básicas: abrir, cerrar y abrir su web, con sus lanzadores.
- 2.5 Ventana y web mínimas: programas por categoría, con estado y botones.
- 2.6 Bandeja y arranque con Windows. Convive con GPU Swap, sin tocarlo.
- 2.7 Al arrancar, revisar `entorno.json`: rehacer los junctions, variables y ajustes que falten y avisar de lo que no
  cuadre. **Hecho**, y se edita desde la página Entorno.
- 2.8 Consola: la salida de lo que arranca K-Lab y los registros de cada programa, en vivo en su ficha. **Hecho**
  (adelanta el 3.5).

**Hecho cuando:** desde la ventana se encienden y apagan ACE Music, ComfyUI y Echo, y su estado se ve bien.

### Fase 2b: el resto del traslado, de uno en uno

Con el programa ya en marcha, cada traslado se hace por separado y cuando el usuario lo diga, siguiendo «Cómo se
traslada» y apuntando en `entorno.json` lo que se cree:

- ComfyUI a `Imagen` y sus modelos a `Modelos\Imagen\ComfyUI` (con `--models-directory`; el junction que había lo borraba cada actualización de ComfyUI). **Hecho
  (2026-12-18).**
- Unlimited SVG a `Imagen` y su modelo a `Modelos\Imagen\Unlimited SVG`. **Hecho (2026-12-18).**
- `Pruebas` **no se traslada ni se borra** (usuario, 2026-12-18): si algo de ahí interesa, irá a su categoría.
- Revisar con el usuario los restos de `ProjectAI` que no sean programas.

**Hecho cuando:** los programas de terceros arrancan desde `E:\K-Lab`. En `ProjectAI` solo quedan los proyectos propios,
GPU Swap y los junctions que ellos usan.

### Fase 3: ficha completa

- 3.1 Versión instalada, según el tipo (git, ejecutable, paquete de Python, enlace). **Hecho (2026-12-18).**
- 3.2 Espacio en disco desglosado (entorno, salida, cachés...), medido en segundo plano y guardado. **Hecho.**
- 3.3 Dependencias: Python, CUDA y paquetes de cada entorno, con avisos (`uv pip check`). **Hecho.**
- 3.4 Modelos: sección propia, con lo que ocupan, su variante, quién los usa y los que no tienen dueño. **Hecho.**
  De ComfyUI se sabe que son suyos, no qué workflows usan cada uno.
- 3.5 Logs: los últimos, en vivo y con búsqueda. **Hecho** con la consola (2.8).
- 3.6 Configuración: ver y editar con copia previa, y un formulario para los ajustes importantes de los más usados.
  **Hecho.** También desde internet (usuario, 2026-12-18: no hace falta contraseña para esto).
- 3.7 Abrir sus carpetas en el Explorador. **Hecho.**

**Hecho cuando:** la ficha de cada programa responde a «qué versión es, qué ocupa, qué usa y dónde está».

### Fase 4: pasarela de LLM

**Hecha (2026-12-19)**: la pasarela, en `app/src/llm.rs` y `[pasarela]` del manifiesto de Llama-Swap.
Echo y Anyone, en `Texto`; Radio Slop, en `Audio`; los modelos de Echo, en `Modelos`. Los junctions viejos de
`ProjectAI`, quitados: allí solo quedan GPU Swap (fase 5) y `Pruebas`.
El turno lo pide K-Lab solo si nadie tiene ya ese recurso: los programas que piden el suyo siguen igual, y no se
bloquean entre ellos. Con un juego o en pausa se sigue sin turno. `code64k` (Continue) va sin turno.

- 4.1 K-Lab escucha en el 8082 con la API de OpenAI; Llama-Swap pasa a un puerto interno.
- 4.2 `/v1/models` con todos los modelos; cada petición al motor que la sirve, con streaming (SSE).
- 4.3 Turno de gráfica antes de cargar (con el cliente de GPU Swap en Rust de K-Fitness, hasta la fase 5).
- 4.4 Si Llama-Swap está cerrado, K-Lab lo arranca: los programas dejan de lanzar `Llama-Swap.vbs` ellos mismos.
- 4.5 Cambiar Echo, Radio Slop, Anyone y K-Fitness (en sus repos, con su memoria al día): sin rutas a `ProjectAI`,
  y K-Fitness con la dirección de K-Lab en su configuración en vez de la ruta de Llama-Swap en `ia.rs`. Trasladarlos
  a `Texto` (Echo y Anyone) y `Audio` (Radio Slop) (los modelos de Echo a `Modelos\Voz`) y quitar los junctions de `ProjectAI\LLM`.
- 4.6 En la ficha: qué modelo está cargado, quién lo ha pedido y cuánto tarda.

**Hecho cuando:** Open WebUI, Echo y Radio Slop hablan con el LLM a través de K-Lab sin cambiar su configuración.

### Fase 5: la gráfica (GPU Swap dentro)

**Hecha (2026-12-19).** Los turnos, en `core/src/turnos.rs`, `app/src/reparto.rs` y `app/src/api_gpu.rs`; los juegos, en
`core/src/juegos.rs`; hacer sitio entre los programas que no piden turno, en `core/src/hueco.rs` y `app/src/hueco.rs`.
Pasan los tests de GPU Swap con su cliente de Python, y se ha probado con Qwen4, ACE Music, Echo conectado y un trabajo de
música de Radio Slop. Sin hacer: los horarios de 5.4. Lo que cambió al hacerlo:
- Un juego solo cuenta si usa la gráfica (VRAM o motor 3D); K-Fitness y K-Movies no son juegos (usuario, 2026-12-19).
- Ningún programa carga al abrirse, sino al usarlo: K-Lab mira cuándo empieza a cargar uno y no le cabe.
- La pregunta y la cuenta atrás salen en el PC y también en la web, para cuando se usa desde fuera (usuario, 2026-12-19).
- Lo de un turno no se toca, y Echo, Radio Slop y Anyone no llevan prioridad: ya la dicen al pedir turno.

- 5.1 Reescribir GPU Swap en Rust, dentro del núcleo, sin cambiar su comportamiento. Sus 63 tests en Python son la
  especificación. La medición por proceso (contadores PDH) va con el crate `windows`.
- 5.2 Mantener la API del 8095 y `cliente.py`. Probarlo con GPU Swap parado y K-Lab en el 8095, con Echo y Radio
  Slop de verdad, antes de retirar el viejo.
- 5.3 El recurso de GPU de cada programa, en su ficha, con lo que mide.
- 5.4 Preferencias por programa: prioridad, si puede quitar el turno a otro, descarga por inactividad, horarios.
  Planteamiento aceptado (usuario, 2026-12-18), también para los programas que no piden turno (ACE Music, ACE Step,
  ComfyUI):
  - Prioridad por programa (alta, normal, baja), en su ficha.
  - Lo que ocupa cada uno: lo aprendido por GPU Swap y la VRAM medida por K-Lab.
  - Cada manifiesto dice cómo liberar la gráfica sin cerrar el programa cuando se pueda (Llama-Swap y ComfyUI
    descargan sus modelos); si no se puede, se cierra.
  - Al arrancar desde K-Lab o al ver que la gráfica se llena: lo de menos prioridad que lleva un rato sin usarse se
    libera solo, con aviso; si es de igual o más prioridad, o se está usando, K-Lab pregunta («ComfyUI necesita unos
    10 GB; ACE Music ocupa 5,3 GB. ¿Lo cierro?»). Nunca se mata lo que está generando.
  - ComfyUI carga al generar, no al arrancar: K-Lab vigila la VRAM y hace hueco a tiempo.
  - Juegos: Telegram no bloquea la gráfica (usuario, 2026-12-18). GPU Swap lo trae en `juegos_solo_delante` y
    pausa los turnos cuando está a pantalla completa; en K-Lab no va en esa lista.
  - No descargar por falta de sitio si nadie ha pedido turno. GPU Swap lo hace: si lo aprendido de un programa pasa
    del presupuesto (ComfyUI: 11.405 MB de 11.300), se lo pide cada 3 s aunque esté solo. Se arregla aquí, no allí
    (usuario, 2026-12-19).
- 5.5 Retirar GPU Swap, su arranque con Windows y la categoría «Servicios», y dejar su repo con una nota. **Hecho**; su carpeta sigue
  en `ProjectAI` hasta que el usuario diga.

**Hecho cuando:** solo queda un proceso en segundo plano, y Echo y Radio Slop siguen pidiendo turno igual que antes.

### Fase 6: pasarela de voz

**Hecha (2026-12-19).** Cada motor es un programa aparte (usuario, 2026-12-19): Libra en la gráfica (`voz/libra`,
puerto 8084) y Parakeet en la CPU (`voz/parakeet`, 8087), los dos solo en este PC. Se les habla por el
8082 de K-Lab, en `/v1/audio/`: una sola dirección para modelos y voz (`app/src/llm.rs`,
`[voz]` en sus manifiestos). Recurso `voz` en los turnos: compartido y de un programa cada vez, así Echo corta a Radio
Slop aunque quepan los dos. Echo, Radio Slop y `voz.py` de K-Fitness ya lo usan. Medido: el audio es idéntico al de antes;
una frase de 30 letras, 320 ms dentro de Echo y 340 por K-Lab; oír 4 s, 258 y 158 ms. Libra dice frases enteras: «en
streaming» es frase a frase.


- 6.1 Servicio de TTS (Libra) y STT (Parakeet v3) en `Voz`, con la API de OpenAI y audio en streaming.
- 6.2 Cambiar Echo y Radio Slop para que lo usen (en sus repos, con su memoria al día), midiendo la latencia de Echo
  antes y después.
- 6.3 Un solo modelo de voz en VRAM aunque lo usen los dos a la vez, con turno de gráfica.

**Hecho cuando:** Echo y Radio Slop hablan con la voz de K-Lab y Libra está cargado una sola vez.

Para el final, cuando esté todo lo demás (usuario, 2026-12-19): que Open WebUI use esta voz (motor de audio OpenAI, con
base `http://127.0.0.1:8082/v1`).

### Fase 7: actualizaciones y cuentas

- 7.1 Cuentas: Hugging Face (la clave, donde la leen las herramientas), GitHub (para no quedarse sin consultas a su API)
  y Civitai. **Hecho** (`app/src/cuentas.rs`, en Ajustes): cada clave se comprueba en su web antes de guardarla.
- 7.2 Comprobar si hay versión nueva del programa, de los nodos de ComfyUI y de los paquetes de Python, dos veces al
  día. **Hecho (2026-12-18, adelantado).** Los modelos, no.
- 7.3 Antes de actualizar: novedades, tamaño de la descarga y qué se va a tocar. **Hecho** (el tamaño, cuando se sabe).
- 7.4 Actualizar desde K-Lab con copia previa y vuelta atrás. **Hecho**: programas, nodos y paquetes sueltos. Los
  paquetes solo donde el programa no elige sus versiones (ComfyUI), sin tocar PyTorch y deshaciendo si algo no encaja.
- 7.6 Novedades: modelos y herramientas que salen, por categorías, con resumen en inglés del Qwen 4 local. **Hecho** (`app/src/noticias.rs`).
- 7.7 Actualizar modelos. **Hecho** (`app/src/act_modelos.rs`): una vez al día se comparan con su página
  (`datos\origenes.json` dice de dónde salió cada uno); al pedirlo se bajan diciendo antes los GB, se prueban y el de
  antes se guarda hasta que el usuario dice que el nuevo funciona. Uno que sustituye a otro, solo como aviso.
- 7.8 Apuntar solos los modelos nuevos (`act_modelos/apuntar.rs`) y «Descargar modelo» a partir de un enlace
  (`act_modelos/descargar.rs`). **Hecho (2026-12-19).** Lo que no se encuentra, se pregunta, y la respuesta se comprueba.
- 7.9 Página «Descargas», debajo de Sandbox (usuario, 2026-12-19): lo que se está bajando, con su barra, lo que se quedó a
  medias y lo último que acabó. **Hecho.**
- 7.5 Avisos sin actualizar nada solo. **Hecho**: en el Resumen (con un botón por fila), el menú y la ficha.

**Hecho cuando:** se actualiza ACE Step o ComfyUI desde aquí y se puede deshacer.

### Fase 8: escritorio completo

Va después del Sandbox, y lo del móvil, lo último (usuario, 2026-12-19).

- 8.1 Pestañas con la web de cada programa (o una ventana por programa).
- 8.2 El icono de la bandeja enseña el estado de la gráfica con un punto: azul, cargada sin usar; verde, en uso; ámbar, en pausa.
  **Hecho (2026-12-20).**
- 8.3 Notificaciones de Windows (`app/src/notificar.rs`): lo que acaba (descargas, actualizaciones, pruebas del Sandbox) y, una vez al
  día, lo que sale nuevo; cada tipo se quita en Ajustes, y con un juego abierto esperan. **Hecho (2026-12-19).** También los
  programas que no arrancan y las esperas largas de la gráfica (2026-12-20).
- 8.4 Integraciones: comandos de K-Desktop (abrir, pausa, `--liberar` y `K-Lab <nombre>`, en
  `docs/comandos.md`) y tarjeta en KobaNet. **Hecho (2026-12-20).**
- 8.7 Lo que abre K-Lab por una petición se cierra solo tras un rato sin uso (`app/src/reposo.rs`); lo que abre el usuario, no.
  Un valor general en Ajustes y, si se quiere, uno de cada programa y de cada modelo. **Hecho (2026-12-20).**
- 8.5 La web en el móvil: repasar todas las páginas (textos solapados, columnas estrechas, nombres cortados).
  **Hecho (2026-12-20).**
- 8.6 App de Android como la de KobaNet: la propia web dentro de una app (`android/`). En casa entra directa y fuera, por
  el VPS; se descarga desde Ajustes. **Hecho (2026-12-20).**

**Hecho cuando:** K-Lab se usa a diario desde su ventana sin abrir el navegador.

### Fase 9: Sandbox

Orden (propuesto al usuario el 2026-12-19, que dio el visto bueno para empezar): LLM y traductores (se estrena con Hy-MT3
contra Hy-MT2), imagen con ComfyUI, voz en los dos sentidos, y adoptar o borrar candidatos. Cada prueba es: qué se
compara, un conjunto fijo de entradas y un resultado guardado. Un modelo entero antes de pasar al siguiente, con un solo
turno de gráfica. Se mide en frío y ya cargado, con el máximo de VRAM y RAM; lo que no se puede puntuar solo se juzga a
ciegas.

**LLM y traductores: hecho** (`app/src/sandbox.rs`, `sandbox/pasar.rs`; página «Sandbox»). Las pruebas se crean y se guardan
en K-Lab (usuario, 2026-12-19: no dependen de los datos de ningún programa): un prompt con `{texto}` y una lista de
textos, con su respuesta de referencia si se quiere, en `Sandbox\Pruebas`. Cada modelo que pasa una prueba deja un archivo en
`Sandbox\Resultados\<prueba>`, así que uno nuevo se pasa solo y se compara con los de antes; si la prueba cambia, los de antes
se ven aparte. Los GGUF los carga un `llama-server` del Sandbox (gráfica o CPU); los de Llama-Swap, Llama-Swap. Turno
`sandbox`, de fondo y con la gráfica entera: si se la quitan, ese modelo se repite.

**Voz: hecho, en los dos sentidos** (`sandbox/voz.rs`). Se habla directamente con cada motor, sin pasar por Echo ni por ningún otro
programa: el Sandbox abre uno propio en un puerto libre, y el que usan los programas no se toca.
- **Hablar**: una fila por modelo, y en ella se elige su voz entre las del idioma de la prueba, o varias (usuario, 2026-12-19: la
  lista de todas las voces no se sostiene con muchos modelos). Una prueba también puede pedir que todos clonen la misma
  muestra. Se juzga de oído, a ciegas si se quiere, y todas suenan al mismo volumen. Los que no valen, en gris y con el motivo.
- **Transcribir**: audios (elegidos o grabados con el micrófono) y lo que dicen. Se puntúa solo, por las palabras falladas, con cada fallo
  señalado. La interfaz deja los audios en WAV de 16 kHz, en `Sandbox\Pruebas\Audios`.
- **Candidatos**: un motor que se está probando solo necesita `Sandbox\Candidatos\<nombre>\motor.toml` (ver
  `docs/manifiestos.md`). No queda ninguno: los que había se adoptaron o se borraron.
- Las voces que se clonan y las imágenes de partida se pueden volver a usar en otra prueba (`sandbox/partidas.rs`): guardan el nombre de
  su archivo, y las que el usuario guarda no se borran aunque no las use ninguna.
- El texto de la muestra que se clona lo puede escribir uno de los modelos de transcribir, el que se elija.

**Visión: hecho.** Va dentro de Texto (usuario, 2026-12-19): al hacer la prueba se elige «Solo texto» o «Sobre imágenes», y cada pregunta lleva
entre una y cuatro. Solo valen los modelos que ven: los de Llama-Swap con `--mmproj` y los GGUF con su `mmproj` al lado.

**Imagen: hecho** (`sandbox/comfy.rs`). K-Lab lanza en ComfyUI los flujos de texto a imagen que ya hay, cambiando el prompt, la
semilla y el tamaño, que encuentra solo; la imagen va a los resultados y no a la carpeta de salida. Los flujos los convierte la
propia web de ComfyUI en una ventana oculta: el nodo `workflow-to-api-converter-endpoint` se equivoca con los subgrafos. En
frío, `POST /free` y sin la caché de Windows; ya cargado, la media de las demás imágenes.

**Edición: hecho.** Cada caso es una imagen, o varias, y una instrucción, y los resultados se ven junto a la original. La interfaz
deja las imágenes en un megapíxel con los lados múltiplos de 32, y se guardan en `Sandbox\Pruebas\Imagenes` con su huella por
nombre. K-Lab se las da a ComfyUI en `input\k-lab-sandbox`, que borra al acabar. En los flujos de varias, el orden lo dicen las
entradas numeradas del nodo que las junta (`image1`, `images.image_2`): las que sobran se quitan y las que faltan se añaden
como la última. El resultado toma el tamaño de la primera.

«Probar modelos» enseña todos los flujos: los que no valen para esa prueba, en gris y con el motivo.

Crear y editar son la misma pestaña (usuario, 2026-12-19): al hacer la prueba se elige «Solo crear», «Una referencia» o «Varias
referencias», como en vídeo. Por dentro siguen siendo dos tipos, `imagen` y `edicion`.

**Música: hecho** (`sandbox/voz.rs`, `conectores/`), con ACE Music v1 Flash y ACE Step 1.5 Turbo y XL. Cada canción es un estilo y una
letra, o instrumental, con la misma duración para todos. El Sandbox abre su propia copia de cada programa y guarda las canciones en
sus resultados, en FLAC. Al pasar de una versión a otra, sigue por el mismo segundo.

**Embeddings: hecho** (`sandbox/embeddings.rs`). Unos documentos y unas preguntas, con cuál responde a cada una; se puntúa
solo: cuántas veces queda el primero o entre los tres primeros. Los GGUF de embeddings se reconocen por su cabecera
(`pooling_type`) y los carga el `llama-server` del Sandbox, en la gráfica o en la CPU. El prefijo que quiere cada modelo lo pone
K-Lab (tabla `PREFIJOS`); uno que no esté en la tabla va sin él.

**Vídeo: hecho** (`sandbox/comfy/video.rs`), con LTX 2.5 y MiniMax H3. Cada prueba parte solo de un prompt, de la imagen del
principio, o de la del principio y la del final; la misma duración y el mismo tamaño para todos (el de la imagen, si la hay). En LTX
las medidas van en las casillas con título `Width`, `Height` y `Duration`. En MiniMax todo va dentro del nodo Extender, y se le
cambia el número para no pisar el proyecto del usuario. «Regenerate 1080p» no entra: parte de un vídeo ya hecho.

**Quitar el fondo y ampliar: hecho (2026-12-20)** (`sandbox/comfy/variantes.rs`), dentro de la pestaña Imagen (usuario, 2026-12-20). Cada caso es una imagen, sin instrucción. Los flujos
que hacen esto llevan varios modelos dentro, y cada uno sale como uno más: los que se eligen con un interruptor del flujo (Steppe o
SeedVR2, RMBG 3.0) y cada BiRefNet que haya en el disco. Ampliar es 2 o 4 veces, igual para todos. La semilla es la de cada flujo. Al
comparar, la lupa enseña el mismo trozo en todos, y un recorte se ve sobre cuadros, blanco, negro o verde.

**Decidir: hecho (2026-12-21)** (`sandbox/decidir.rs`, `decidir/`). Modelos «System One», como Jev de TypeSafe AI pero en
local: un documento y unas preguntas cerradas (sí o no, una opción, un nivel), las mismas para todos los documentos, y la
probabilidad de cada respuesta. Se puntúa solo con la respuesta buena de cada documento (corregirla no repite nada): aciertos,
«seguro y mal», la parte que se podría dejar decidir sola acertando el 95 % y la calibración. Candidatos: Beveridge-Large-C y
Laya (multilingual y typed-decisions), en `Modelos\Texto\Decisiones`; los modelos de lenguaje entran respondiendo en JSON
con la forma obligada, para compararlos.

El Sandbox va por categorías, una pestaña cada una (usuario, 2026-12-19). Todas hechas.

**Candidatos de voz (usuario, 2026-12-19).** Adoptados, cada uno como su programa en Voz: **ZONOS3** (gráfica; clona voces en español
y en inglés), **Kokoro** y **Paradee** (CPU). **VelvetVoice, borrado**: solo habla inglés, y ZONOS3 ya clona en inglés; medía 6-7x en
la CPU con 1,6 GB de RAM, 17-27x en la gráfica con 0,6 GB de VRAM, y ocupaba 6 GB. **Canary**, borrado: fallaba algo menos que Parakeet (4,7 frente a 5,8 % en español), pero con pocos audios, más lento y sin reconocer el idioma.

Un motor de voz nuevo trae su propio código: K-Lab le hace la carpeta y el entorno, pero la pieza que lo conecta se
escribe a mano.

- 9.1 Añadir un candidato: de dónde sale (Hugging Face, GitHub), qué variante y cuánto ocupa, antes de bajarlo.
- 9.2 Instalación aislada en `Sandbox\Candidatos` (su propio entorno, sin tocar los programas).
- 9.3 Tareas (TTS, STT, música, imagen, LLM...) con conjuntos de prueba fijos: las mismas frases para todos los TTS,
  las mismas letras para la música.
- 9.4 Misma entrada a varios motores, resultados guardados en `Sandbox\Resultados` con todos sus datos (parámetros,
  semilla, tiempo, pico de VRAM).
- 9.5 Comparar: escucharlos o verlos uno al lado de otro, a ciegas si se quiere, con nota y comentarios.
- 9.6 Al final, el candidato se adopta (pasa a su categoría con su manifiesto) o se borra con todo lo suyo, dejando
  apuntado el veredicto y las medidas.

**Hecho cuando:** un TTS nuevo se baja, se compara con Libra y se adopta o se borra sin dejar restos.

## Decisiones

| Decisión | Estado |
|---|---|
| Nombre | **K-Lab** (usuario, 2026-12-18) |
| Ubicación | **`E:\K-Lab`**, con todo lo de `ProjectAI` trasladado dentro; `ProjectAI` desaparece (usuario, 2026-12-18) |
| Tecnología | **Como K-Fitness: Tauri 2, núcleo en Rust, interfaz en React + TypeScript** (usuario, 2026-12-18) |
| Repo | **`Kobayashi82/K-Lab`, público**, con réplicas en el VPS, GitLab y GitHub (usuario, 2026-12-18) |
| Copiar o mover | **Mover**, con junction temporal en la ruta vieja (usuario, 2026-12-18) |
| Cuándo trasladar | **Ya, a mano**, antes del programa; **primero la pila de LLM** (usuario, 2026-12-18) |
| Carpetas y categorías | **Audio, Imagen, Texto, Voz, Motores, Modelos, Cache, Sandbox** (Motores aparte de Texto); sin Laboratorio ni Proyectos (usuario, 2026-12-18) |
| Modelos | **Centralizados en `Modelos`**, por categoría; K-Lab apunta cada programa allí (usuario, 2026-12-18) |
| Ollama | **Se quita**: no aporta nada que no haga Llama-CPP y no tiene modelos (usuario, 2026-12-18) |
| Pasarela de LLM | **Sí**, en el 8082 (usuario, 2026-12-18) |
| Pasarela de voz | **Sí**, después de la de LLM; Echo y Radio Slop se adaptan (usuario, 2026-12-18) |
| GPU Swap | **Absorbido** (fase 5), reescrito en Rust, misma API (usuario, 2026-12-18) |
| Temperatura y consumo de la CPU | **No se ponen**: harían falta LibreHardwareMonitor, su controlador y permisos de administrador siempre, por dos cifras informativas (usuario, 2026-12-18) |
| Proyectos propios | Echo, Radio Slop, Anyone y K-Fitness **no se tocan hasta tener lo básico**; se cambian en las fases 4 y 6 (usuario, 2026-12-18) |
| Nada fuera de K-Lab | Motores y datos grandes dentro de `E:\K-Lab` (Strata con `STRATA_COMPONENTS_DIR`) (usuario, 2026-12-18) |
| Hugging Face | Lo que bajamos, ordenado con `--local-dir`; la caché solo para lo que bajan los programas, y K-Lab permite ordenarlo (usuario, 2026-12-18) |
| Sandbox | Antes «Zona de pruebas»; la sección, en la fase 9, con las pasarelas ya hechas para comparar (usuario, 2026-12-18) |
| Sin «Proyectos» | Radio Slop en Audio, Echo y Anyone en Texto; GPU Swap en Sistema («Servicios») hasta absorberlo (usuario, 2026-12-18) |
| Avisos de actualizaciones | De los programas y de sus dependencias (usuario, 2026-12-18): fase 7.2 y 7.5 |

## Riesgos

- **Que se quede a medias por ser grande.** Por eso cada fase deja algo usable; la 1 ya deja todo ordenado aunque no
  se siga.
- **La pila de LLM va primero y es la que más se usa** (Echo, Radio Slop, Anyone, K-Fitness, Open WebUI). El
  junction la cubre mientras se cambian las referencias; se hace con todo cerrado y se prueba con cada uno.
- **Referencias olvidadas.** El inventario las lista; el junction cubre lo que falte, y al quitarlo se ve.
- **Entornos de Python con rutas absolutas** (Open WebUI, runtime de ACE Music). Se rehacen o se corrigen uno a uno.
- **La pasarela añade un salto** entre los programas y el modelo: tiene que pasar el streaming sin retraso y, si
  K-Lab se cae, se cae el LLM para todos. Llama-Swap sigue pudiendo usarse directamente en su puerto como salida de
  emergencia.
- **La voz de Echo es en tiempo real.** Si la pasarela de voz añade latencia que se nota, Echo vuelve a cargar su
  propio modelo.
- **Romper los turnos de la gráfica.** La fase 5 mantiene la API, pasa los tests a Rust y prueba con los programas
  reales antes de retirar el viejo.
- **Las pestañas de Tauri 2 son experimentales.** La salida es una ventana por programa.
- **Medir disco y dependencias puede ser lento** (cientos de GB). Se calcula en segundo plano y se guarda.
