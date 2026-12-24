<div align="center">

# 🧪 K-Lab

**Todo lo de IA del PC, en un solo sitio.**

Instala, abre, cierra, actualiza y configura los programas de IA, reparte la gráfica entre ellos<br>
y compara modelos nuevos con los que ya tienes.

**Español** · [English](README.en.md)

</div>

Con el tiempo, un PC con IA local acaba lleno de programas: generadores de música, ComfyUI, servidores de LLM, voces,
transcripción, asistentes propios… Cada uno con su carpeta, su forma de arrancar, su versión, sus modelos de varios GB
y su web en un puerto distinto. K-Lab los reúne: una ficha para cada programa, una sola gráfica bien repartida y un
laboratorio para decidir con datos qué modelo se queda.

## Qué hace

- **Catálogo.** Cada programa con su ficha: versión, si está encendido, qué ocupa (modelos, entorno, salida), qué
  dependencias usa (Python, torch, CUDA), sus logs y su configuración.
- **Abrir y cerrar.** Con sus propios lanzadores, sin tocar el programa. Su web se abre dentro de la ventana de K-Lab.
- **Actualizar.** Avisa de versiones nuevas, dice cuánto hay que bajar y guarda una copia para volver atrás.
- **Orden.** Cada programa en su carpeta por categoría (audio, imagen, texto, voz…) y todos los modelos juntos y
  ordenados, sin romper nada de lo que apunta a ellos.
- **Una sola puerta.** Los programas piden el LLM y la voz (TTS, STT) a K-Lab con la API de OpenAI, y K-Lab elige el
  motor, pide turno de gráfica y carga el modelo una sola vez para todos.
- **Gráfica.** Turnos de VRAM entre programas, prioridades y medición real por proceso. Es
  GPU Swap (el antiguo programa de turnos) integrado en K-Lab, con la misma API.
- **Laboratorio.** La misma entrada a varios motores (TTS, música, imagen, LLM…), resultados guardados con tiempos y
  VRAM, y comparación lado a lado, a ciegas si se quiere.
- **Modelos nuevos.** Se prueban aislados, se comparan con los instalados y se adoptan o se borran sin dejar restos.
- **Desde fuera.** La misma interfaz como web, en la red local y a través de KobaNet, también en el móvil: con el
  navegador o con su [app de Android](android/README.md).
- **Se cuida solo.** Lleva su propio registro, copia sus datos a diario y se repone si un archivo se daña.

## Tecnología

- **Tauri 2** con el núcleo en **Rust**: un solo exe, con icono en la bandeja y arranque con Windows.
- **React + TypeScript** (Vite) para la interfaz, la misma en la ventana y en la web.
- **WebView2** para abrir la web de cada programa dentro de K-Lab.

## Estado

En uso a diario, con todas las fases del [plan](plan.md) hechas. Cómo se describe un programa, en
[docs/manifiestos.md](docs/manifiestos.md); los comandos, en [docs/comandos.md](docs/comandos.md); y lo que K-Lab hace consigo
mismo (registro, copias, avisos y quién puede entrar), en [docs/por-dentro.md](docs/por-dentro.md).
