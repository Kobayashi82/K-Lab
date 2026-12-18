# K-Lab: plan

> Este documento es el plan. Cuando empiece el código, el diseño vivo pasará a `docs/` y aquí solo quedarán las fases
> y su estado.
>
> **Estado (2026-12-18):** fase 0 en marcha. Hecho el inventario (0.1 y 0.2): `docs/inventario.md`. Faltan el
> formato del manifiesto (0.3), las decisiones (0.4) y las carpetas (0.5).

## La idea

Un solo programa para administrar todo lo de IA que hay en el PC: los programas de otros (ACE Music, ACE Step,
ComfyUI, Open WebUI, Llama-Swap, Ollama, STT, TTS...) y los propios (Echo, Radio Slop, Anyone, Unlimited SVG...).
Desde él se ve qué hay instalado, qué versión es, qué ocupa, si está encendido, y se abre, se cierra, se actualiza
y se configura. Además reparte la gráfica, como hace hoy GPU Swap, y tiene un laboratorio para probar modelos nuevos
y compararlos con los que ya están instalados.

Todo pasa a vivir en **`E:\K-Lab`**: el programa y lo que administra. Lo de `E:\ProjectAI` se va trasladando
programa a programa, ordenado, y al final `ProjectAI` desaparece.

Cuatro piezas:

1. **Gestor**: el catálogo de programas, con una ficha completa de cada uno.
2. **Traslado**: llevar cada programa de `ProjectAI` a su sitio en `K-Lab` sin romper nada.
3. **Gráfica**: los turnos de la VRAM, las preferencias y lo que ocupa cada cosa. Es GPU Swap, absorbido.
4. **Laboratorio**: pruebas y comparaciones por tipo de tarea (TTS, STT, música, imagen, LLM...).

## Estructura de `E:\K-Lab`

Una carpeta por categoría y, dentro, una por programa. Las categorías son las mismas que ve el catálogo.

```
E:\K-Lab\
  K-Lab\              el programa (este repo): código, manifiestos, plan
  Audio\              ACE Music, ACE Step
  Imagen\             ComfyUI, Unlimited SVG
  Texto\              Llama-Swap, Strata, Llama-CPP, Ollama, Open WebUI, modelos LLM
  Voz\                STT, TTS
  Propios\            Echo, Radio Slop, Anyone
  Laboratorio\        pruebas, conjuntos de prueba y resultados (lo de ProjectAI\Pruebas)
  Zona de pruebas\    modelos candidatos aún sin adoptar (fase 8)
```

Reglas:

- **Sin acentos ni eñes en las carpetas de categoría** («Audio», no «Música»): algunas librerías de IA en Windows
  fallan con rutas que no son ASCII. Los programas sí pueden tener espacios, como ya pasa en `ProjectAI`.
- **El repo solo tiene el programa.** Los programas trasladados van al lado, nunca dentro: sus cientos de GB de
  modelos no pueden acabar en git.

- **Los modelos se quedan con su programa**, salvo los compartidos de verdad (los LLM que sirve Llama-Swap van en
  `Texto\Modelos`). Así, borrar un programa borra lo suyo.
- **Nombres con mayúscula inicial** para las carpetas de K-Lab. Las de cada programa conservan su
  nombre de siempre («ACE Music», «ComfyUI»).
- **La salida de cada programa sigue dentro de su carpeta** (`Output`). Si un día conviene juntarla, se hace en el
  catálogo, no moviendo archivos.

## Cómo se traslada un programa

Mover dentro del mismo disco (E: → E:) es instantáneo y no ocupa espacio; copiar duplicaría cientos de GB de modelos
(en E: quedan 673 GB libres). Por eso se **mueve**, con una red de seguridad:

1. **Mirar qué apunta a él**: K-Desktop, KobaNet, Llama-Swap (`config.yaml`), los lanzadores `.vbs`/`.ps1`, otros
   programas (Radio Slop → ACE Music, Echo → Llama-Swap...), el arranque con Windows, las tareas programadas, los
   accesos directos, y las rutas absolutas de dentro (venvs, enlaces como `ACE Step\Output`, que es un junction con
   ruta absoluta).
2. **Cerrarlo** y comprobar en GPU Swap que no tiene turno.
3. **Moverlo** a su sitio en `K-Lab` y **dejar en la ruta vieja un enlace** (junction) a la nueva: todo lo que aún
   apunte a `ProjectAI` sigue funcionando.
4. **Arreglar lo de dentro**: los entornos de Python guardan rutas absolutas. Los `.venv` de uv se rehacen con
   `uv sync`; los que no se puedan rehacer, se revisan a mano.
5. **Actualizar las referencias** de la lista del paso 1 a la ruta nueva.
6. **Comprobar** que arranca, responde y que lo que depende de él sigue funcionando.
7. **Quitar el enlace** de la ruta vieja. Si algo falla, se ve en ese momento y el enlace se vuelve a poner.
8. **Escribir su manifiesto** en K-Lab y apuntarlo en la lista de trasladados.

Orden: primero lo que nadie usa (Unlimited SVG, Pruebas), luego los programas sueltos (ACE Step, ACE Music, Open
WebUI, STT, TTS), después los propios (Echo, Radio Slop, Anyone) y al final lo que usa todo el mundo (la pila de
Llama-Swap, ComfyUI). GPU Swap no se traslada: se absorbe en la fase 5.

## Principios

- **K-Lab no modifica los programas por su cuenta.** Usa sus propios lanzadores (`Start.vbs`, `Update.ps1`...). Si
  un programa se actualiza, lo que se rompe como mucho es su ficha, no el programa.
- **Cada programa se describe en un manifiesto** (un archivo pequeño por programa): carpeta, cómo se arranca, se
  cierra y se actualiza, puertos, web, de dónde sale la versión, dónde están sus modelos y su configuración, y su
  recurso de GPU. Para añadir un programa nuevo se escribe un manifiesto, no código.
- **Tipos de programa con su adaptador**, para no repetir lógica: «lanzadores .vbs/.ps1», «proyecto git + uv»,
  «ComfyUI portable», «modelo de Llama-Swap», «ejecutable con servicio». Cada adaptador sabe sacar la versión, las
  dependencias y el estado de su tipo.
- **Nada se rompe para los que ya usan GPU Swap.** La API del puerto 8095 y `cliente.py` siguen igual: Echo, Radio
  Slop, Anyone y K-Fitness no notan el cambio.
- **Las descargas se avisan.** Antes de actualizar o bajar un modelo se enseña el tamaño en GB (hay cuota de unos
  800 GB al mes). Al actualizar se mantiene la misma variante (cuantización, formato).
- **Antes de actualizar, copia.** Cada actualización guarda lo necesario para volver atrás.
- **Antes de borrar, confirmar.** Nada de `ProjectAI` se borra sin que el usuario lo confirme.
- **Se ve desde fuera.** Igual que GPU Swap, la web se puede abrir desde la LAN, el VPS y KobaNet.

## Arquitectura

```
            ┌──────────────── K-Lab.exe (Tauri: núcleo en Rust) ───────────────────────┐
            │  catálogo + manifiestos │ estado y salud │ actualizaciones │ gráfica      │
            │  (adaptadores por tipo) │ (puertos, PIDs)│ (copia/rollback)│ (GPU Swap)   │
            │             traslado │ laboratorio (tareas, motores, resultados)          │
            └───────────────┬───────────────────────────────┬──────────────────────────┘
                            │ API HTTP + SSE                │ API 8095 (compatible)
               ┌────────────┴────────────┐          Echo, Radio Slop, Anyone, K-Fitness
               │ Ventana (WebView2, con  │
               │ la web de cada app)     │
               │ Web en la LAN, el VPS   │
               │ y KobaNet               │
               └─────────────────────────┘
```

Se hace **como K-Fitness** (decisión del usuario, 2026-12-18): un solo exe, mismo tipo de proyecto, y lo que ya
está resuelto allí se copia.

- **Núcleo en Rust (Tauri 2)**: catálogo, estado, acciones, actualizaciones, traslado, gráfica y laboratorio. Sirve
  la API y la web en la LAN, igual que K-Fitness sirve la suya en el 7110. Arranca con Windows con `--oculto`
  (solo el icono de la bandeja).
- **Interfaz en React + TypeScript (Vite)**, la misma pila que K-Fitness. Es la misma interfaz en la ventana y en la
  web; lo que no debe hacerse desde la red (ejecutar programas, editar configuraciones) queda solo en la ventana del
  PC, con comandos de Tauri.
- **La web de cada programa, dentro de la ventana**: en una página web normal no se puede siempre (muchas webs
  prohíben que las metan en un iframe), pero en la ventana sí, porque cada vista es un navegador propio. Tauri 2
  puede poner varias vistas en una misma ventana (pestañas), pero esa función aún está marcada como experimental. Si
  diera problemas, cada programa abre su web en una ventana propia de K-Lab.
- **Los motores del laboratorio** (TTS, ACE Music, ComfyUI...) se llaman por su API o como programas aparte, así
  que el lenguaje del núcleo no limita lo que se puede probar.
- **De K-Fitness se aprovecha**: bandeja, arranque con Windows que sigue al exe, diálogos de Windows, servir la web en
  la LAN, ventanas WebView2 (todas con los mismos `BROWSER_ARGS`), el cliente de GPU Swap en Rust y la forma de
  compilar (`npm run tauri build`, cerrando antes el exe).

## Inventario de partida (a completar en la fase 0)

| Programa | Destino | Tipo | Arranque / cierre | Web / API | GPU Swap | Notas |
|---|---|---|---|---|---|---|
| ACE Music | Audio | ejecutable con servicio | `Start/Close.vbs`, `Update.ps1` | 23765 (puente) / 23766 | `acemusic` | MP3 automáticos (`canciones.py`), KobaNet, lo usa Radio Slop |
| ACE Step | Audio | lanzadores | varios `Start*.vbs`, `Close`, `Update` | sí | `acestep` | Turbo / XL / Low VRAM, voces; `Output` es un junction absoluto |
| ComfyUI | Imagen | portable | `Terminal.vbs`, `Close`, `Update` | 8188 | `comfyui` | workflows de solo lectura a propósito; `Input`/`Output` son enlaces relativos |
| Unlimited SVG | Imagen | propio | `Unlimited SVG.bat` | 7791 | | descarga solo el modelo |
| Llama-Swap | Texto | servidor de modelos | `Llama-Swap.vbs` | 8082 | `qwen4`, `bonsai` | `config.yaml` fuera de git, rutas a Strata |
| Strata / Llama-CPP / Ollama | Texto | motores LLM | vía Llama-Swap | | | modelos en `LLM\Models`, caché HF |
| Open WebUI | Texto | venv | | sí | | `LLM\Open WebUI` |
| STT, TTS | (dentro de Echo) | modelos | | | | Libra y Parakeet v3 viven en `Echo\models` |
| Echo | Propios | git + uv | `Echo Close.vbs`... | | cliente | |
| Radio Slop | Propios | git + uv | | 23790 (canciones) | cliente | app Android |
| Anyone | Propios | git + uv | | | cliente | traductor en 8098 |
| GPU Swap | (se absorbe) | git + uv | `GPU Swap.vbs` | 8095 | — | arranca con Windows |
| Pruebas | Laboratorio | carpeta | — | — | — | |

## Fases

Cada fase termina con algo que ya se puede usar. «Hecho cuando» es la prueba de que la fase está cerrada.

### Fase 0: inventario y decisiones

- 0.1 Recorrer `E:\ProjectAI` (y lo que haya fuera: STT, TTS) y rellenar la tabla de arriba: cómo arranca, cómo
  cierra, cómo se actualiza, de dónde sale la versión, puertos, carpetas de modelos, salida, configuración, logs,
  Python/torch/CUDA que usa y **qué apunta a él desde fuera** (para el traslado).
- 0.2 Tamaño de cada programa y de sus modelos.
- 0.3 Agrupar los programas en tipos y definir el formato del manifiesto con ejemplos reales (ACE Music, ComfyUI,
  Echo).
- 0.4 Cerrar las decisiones pendientes.
- 0.5 Crear las carpetas de categoría de `E:\K-Lab`. (El repo con sus réplicas ya existe desde el 2026-12-18.)

**Hecho cuando:** hay un manifiesto escrito a mano para cada programa, la lista de referencias de cada uno y las
decisiones están tomadas.

### Fase 1: núcleo y catálogo

- 1.1 Proyecto Tauri 2 + React con la misma estructura que K-Fitness (`app/` en Rust, `ui/` en React). El núcleo
  carga los manifiestos y los valida.
- 1.2 Estado de cada programa: encendido o apagado (puerto, proceso, comprobación de salud), desde cuándo y sus PIDs.
- 1.3 Acciones básicas: abrir, cerrar y abrir su web, usando sus lanzadores.
- 1.4 Ventana y web mínimas: lista de programas por categoría, con estado y botones. La web en la LAN solo enseña;
  encender y apagar desde fuera se decide aparte.
- 1.5 Icono en la bandeja y arranque con Windows. Convive con GPU Swap, sin tocarlo.

Los manifiestos admiten las dos rutas (`ProjectAI` y `K-Lab`): así el catálogo funciona antes, durante y después del
traslado.

**Hecho cuando:** desde la web se encienden y apagan ACE Music, ComfyUI y Echo, y su estado se ve bien.

### Fase 2: traslado

- 2.1 Herramienta de traslado en K-Lab: busca las referencias, cierra el programa, mueve, deja el enlace, actualiza
  las referencias conocidas, comprueba y quita el enlace. Siempre con confirmación y un registro de lo que ha hecho.
- 2.2 Trasladar en el orden de arriba, de uno en uno, comprobando cada uno antes de pasar al siguiente.
- 2.3 Lo que no sea un programa (cachés, `desktop.ini`, iconos, restos) se revisa con el usuario: a K-Lab, o a la
  papelera.
- 2.4 Cuando `ProjectAI` quede vacío (salvo GPU Swap, que se va en la fase 5): confirmar y borrarlo.

**Hecho cuando:** todo lo que se usa arranca desde `E:\K-Lab`, sin enlaces a la ruta vieja.

### Fase 3: ficha completa

- 3.1 Versión instalada (según el tipo: git, pip, ejecutable, archivo de versión).
- 3.2 Espacio en disco desglosado: modelos, entorno (venv/runtime), salida, cachés. Lo que tarde en calcularse se
  guarda en caché.
- 3.3 Dependencias: Python, torch, CUDA y paquetes clave, con avisos (por ejemplo, dos copias de torch iguales).
- 3.4 Modelos: cuáles hay, qué ocupan, cuál se usa y su variante.
- 3.5 Logs: los últimos, en vivo, y con búsqueda.
- 3.6 Configuración: ver y editar sus archivos con copia previa; para los programas más usados, un formulario con los
  ajustes importantes en vez del archivo en bruto.
- 3.7 Carpetas: abrir la salida, los modelos y la configuración en el Explorador.

**Hecho cuando:** la ficha de cada programa responde a «qué versión es, qué ocupa, qué usa y dónde está».

### Fase 4: actualizaciones

- 4.1 Comprobar si hay versión nueva, según la fuente (git remoto, releases, PyPI, Hugging Face).
- 4.2 Antes de actualizar: novedades, tamaño de la descarga en GB y qué se va a tocar.
- 4.3 Actualizar con copia previa (lo justo para volver atrás: código, entorno o config) y rollback con un botón.
- 4.4 Después de actualizar, comprobar que arranca y responde; si no, ofrecer volver atrás.
- 4.5 Avisos de actualizaciones disponibles (sin actualizar nada solo).

**Hecho cuando:** se actualiza ACE Step o ComfyUI desde aquí y se puede deshacer.

### Fase 5: la gráfica (GPU Swap dentro)

- 5.1 Reescribir GPU Swap en Rust, dentro del núcleo, sin cambiar su comportamiento. Sus 63 tests en Python son la
  especificación: se pasan a tests de Rust uno a uno. La medición por proceso (contadores PDH de Windows, que hoy
  usa vía pywin32) va con el crate `windows`.
- 5.2 Mantener la API del 8095 y el `cliente.py`: los programas que lo usan no notan el cambio. Probarlo con GPU Swap
  parado y K-Lab escuchando en el 8095, con Echo y Radio Slop de verdad, antes de retirar el viejo.
- 5.3 Unir la información: el recurso de GPU de cada programa aparece en su ficha, con lo que mide.
- 5.4 Preferencias por programa: prioridad, si puede quitar el turno a otro, si se descarga al quedarse sin uso,
  horarios.
- 5.5 Retirar el proceso de GPU Swap y su arranque con Windows; dejar su repo archivado con una nota. Con esto,
  `E:\ProjectAI` queda vacío del todo.

**Hecho cuando:** solo queda un proceso en segundo plano, y Echo y Radio Slop siguen pidiendo turno igual que antes.

### Fase 6: escritorio completo

- 6.1 Pestañas: el panel de K-Lab y la web de cada programa dentro de la misma ventana (vistas múltiples de Tauri 2;
  si siguen siendo experimentales y fallan, una ventana por programa).
- 6.2 El icono de la bandeja enseña el estado de la gráfica (lo que hoy hace el semáforo de GPU Swap).
- 6.3 Notificaciones: actualizaciones, errores al arrancar, turnos.
- 6.4 Integraciones: comandos de K-Desktop, tarjeta en KobaNet y la app Android si hace falta.

**Hecho cuando:** K-Lab se usa a diario desde su ventana sin abrir el navegador.

### Fase 7: laboratorio

- 7.1 Tareas: TTS, STT, música, imagen, LLM, imagen a SVG... Cada una con su entrada (texto, audio, prompt) y su
  salida.
- 7.2 Motores: un adaptador por motor instalado (por su API o su línea de comandos), que pide turno de gráfica antes
  de cargar.
- 7.3 Pruebas: misma entrada a varios motores y resultados guardados con todos sus datos (parámetros, semilla,
  tiempo, pico de VRAM).
- 7.4 Comparar: escucharlos o verlos uno al lado de otro, a ciegas si se quiere, con nota y comentarios.
- 7.5 Conjuntos de prueba fijos por tarea (las mismas frases para todos los TTS, las mismas letras para la música),
  para que las comparaciones sean justas a lo largo del tiempo.
- 7.6 Dar forma a lo traído de `ProjectAI\Pruebas` (Canciones ACE, Qwen4, VelvetVoice, ZONOS3...) como pruebas del
  laboratorio.

**Hecho cuando:** se prueban dos TTS instalados con las mismas frases y se comparan desde la web.

### Fase 8: probar modelos nuevos

- 8.1 Añadir un candidato: de dónde sale (Hugging Face, GitHub), qué variante y cuánto ocupa, antes de bajarlo.
- 8.2 Instalación aislada en `Zona de pruebas` (su propio entorno, sin tocar los programas).
- 8.3 Probarlo en el laboratorio contra los instalados.
- 8.4 Al final, o se adopta (pasa a su categoría con su manifiesto) o se borra con todo lo suyo, dejando apuntado el
  veredicto y las medidas.

**Hecho cuando:** un TTS nuevo se baja, se compara y se adopta o se borra sin dejar restos.

## Decisiones

| Decisión | Estado |
|---|---|
| Nombre | **K-Lab** (usuario, 2026-12-18) |
| Ubicación | **`E:\K-Lab`**, con todo lo de `ProjectAI` trasladado dentro; `ProjectAI` desaparece (usuario, 2026-12-18) |
| ¿Copiar o mover? | Recomendado: **mover con enlace temporal**, porque copiar duplica los modelos |
| Tecnología | **Como K-Fitness: Tauri 2, núcleo en Rust, interfaz en React + TypeScript** (usuario, 2026-12-18) |
| Repo | **`Kobayashi82/K-Lab`, público**, con réplicas en el VPS, GitLab y GitHub (usuario, 2026-12-18) |
| Categorías de carpetas | Recomendado: las de «Estructura»; pendiente de confirmar |
| ¿Absorber GPU Swap? | Recomendado: **sí, en la fase 5**, reescrito en Rust, cuando lo demás esté estable |

## Riesgos

- **Que se quede a medias por ser grande.** Por eso cada fase deja algo usable; la 1 ya sirve para encender y apagar,
  y la 2 deja todo ordenado aunque no se siga.
- **Referencias olvidadas al trasladar** (una ruta en un `.vbs`, en K-Desktop o en el VPS). El enlace temporal las
  cubre mientras tanto; al quitarlo, lo que falle se ve en ese momento.
- **Entornos de Python que guardan rutas absolutas.** Rehacer los `.venv` de uv es rápido; los que no son de uv
  (ACE Step, ComfyUI portable, el runtime de ACE Music) se comprueban uno a uno.
- **Programas que cambian al actualizarse** (rutas, versiones, puertos). Los manifiestos y los adaptadores lo
  aíslan, y la ficha avisa cuando algo no cuadra.
- **Romper los turnos de la gráfica.** La fase 5 mantiene la API, pasa los tests de GPU Swap a Rust y lo prueba con
  los programas reales antes de retirar el viejo. Hasta entonces, GPU Swap sigue como está.
- **Las pestañas de Tauri 2 son experimentales.** La salida es una ventana por programa; no bloquea nada.
- **Medir disco y dependencias puede ser lento** (cientos de GB). Se calcula en segundo plano y se guarda.
