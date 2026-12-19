# Inventario de `E:\ProjectAI` (fase 0)

> Recorrido el 2026-12-18, solo leyendo archivos (sin arrancar nada). Es la base de los manifiestos y de la lista de
> comprobación de cada traslado. Las rutas de la carpeta de usuario se escriben como `%USERPROFILE%`.

## Estado del traslado

| Fecha | Qué | Dónde ha quedado | Junctions en la ruta vieja (hasta la fase 4) |
|---|---|---|---|
| 2026-12-18 | Pila de LLM (probada: Llama-CPP, Bonsai y Strata cargan por Llama-Swap; Open WebUI responde) | `Texto\Llama-Swap`, `Texto\Llama-CPP`, `Texto\Llama-CPP (Bonsai)` (su `models` es un junction a `Modelos\Texto\Bonsai`), `Texto\Strata` (con su motor, antes en `%LOCALAPPDATA%\Strata`: `STRATA_COMPONENTS_DIR`; como Strata escribe siempre su registro de procesos en `%LOCALAPPDATA%\Strata\procs`, esa carpeta es ahora un junction a `Texto\Strata`), `Texto\Open WebUI`; modelos en `Modelos\Texto` (packs y preparados de Strata en `Modelos\Texto\Strata`, que es su `data_dir`); `HF_HOME` = `Modelos\HuggingFace`; volcado de Strata en `Cache\Strata`. Ollama quitado (y `OLLAMA_MODELS`). K-Desktop al día. Copias `*.bak-2026-12-18-klab` junto a cada archivo editado | `ProjectAI\LLM\{Llama-Swap, Llama-CPP, Llama-CPP (Bonsai), Models, HuggingFace}` |
| 2026-12-18 | Motores de `Texto` a `Motores` (Llama-Swap, Llama-CPP, Llama-CPP (Bonsai), Strata). Rutas cambiadas en `config.yaml`, perfiles, `launch`, `install` y `procs` de Strata, `%APPDATA%\Strata\settings.json` y K-Desktop (copias `*.bak-2026-12-18-motores`); `terminal\current`, `%LOCALAPPDATA%\Strata` y los junctions de `ProjectAI\LLM` rehechos; `STRATA_COMPONENTS_DIR` cambiada | `Motores\…` | — |
| 2026-12-18 | Unlimited SVG (probado: su servidor responde en 7791 desde la carpeta nueva; el modelo no se cargó) | `Imagen\Unlimited SVG`; modelo (6,3 GB) en `Modelos\Imagen\Unlimited SVG` (junction desde `model`). Atajos de comandos del venv (`Scripts\*.exe`) rehechos reinstalando sus paquetes sin dependencias, salvo `torchrun` y `torchfrtrace` (habría que bajar torch otra vez; el servidor no los usa). Nada de fuera apuntaba a él | — |
| 2026-12-18 | ComfyUI (probado: arranca desde K-Lab, responde en 8188, ve sus modelos, sin rutas viejas en el registro) | `Imagen\ComfyUI`; modelos (233 GB) en `Modelos\Imagen\ComfyUI` (junction desde `ComfyUI\ComfyUI\models`: muchos nodos leen `folder_paths.models_dir`, que `extra_model_paths.yaml` no cambia). `ComfyUI - Close.ps1` busca `$PSScriptRoot`; icono de `desktop.ini` relativo; la carpeta de salida del workflow «MiniMax Extender» (solo lectura, se le devolvió el atributo); `%LOCALAPPDATA%\ComfyUI-LoRA-Manager\settings.json` (9 rutas); K-Desktop (4 rutas). Copias `*.bak-2026-12-18-traslado` | — (no lo usa ningún proyecto propio) |
| 2026-12-18 | ACE Step y ACE Music (probados: ACE Music responde en 23765 y 23766, ACE Step en 7860) | `Audio\ACE Step`, `Audio\ACE Music`; modelos en `Modelos\Audio\ACE Step` (junction desde `ACE Step\ACE Step\checkpoints`) y `Modelos\Audio\ACE Music` (junction desde `ACE Music\ACE Music\models`; también en `%USERPROFILE%\.config\acemusic\settings.json`). Venv de ACE Step rehecho para su paquete (`uv sync --reinstall-package ace-step`). K-Desktop al día. Venvs del runtime de ACE Music rehechos (2026-12-18): `python.exe`/`pythonw.exe` con `uv venv --allow-existing` (el uv de `runtime\tools`, sin tocar los paquetes), y la ruta de Python de los atajos de `Scripts\*.exe` cambiada en su recurso `UV_PYTHON_PATH` (sin reinstalar torch ni vLLM); copia en `Audio\ACE Music\copia-venvs-2026-12-18`. Ya no dependen de `ProjectAI`; el junction temporal sigue solo para Radio Slop | `ProjectAI\ACE Music`, `ProjectAI\ACE Step` |
| 2026-12-19 | Echo, Anyone y Radio Slop (la radio emite desde aquí y pasan sus tests; Echo y Anyone, sin arrancar) | `Texto\Echo`, `Texto\Anyone`, `Audio\Radio Slop`; modelos de Echo en `Modelos\Voz\Libra`, `Modelos\Voz\Parakeet v3` y `Modelos\Texto\EmbeddingGemma 300M`. Rutas relativas a la carpeta de K-Lab en su código; cambiadas en `radio.db` (copia al lado), K-Desktop y K-Fitness |

## Resumen (de partida)

| Programa | Destino | Tipo | Tamaño | Arranque / cierre / actualizar | Puertos | GPU Swap | Versión (fuente) | Python / torch |
|---|---|---|---|---|---|---|---|---|
| ACE Music | Audio | ejecutable con servicio | 19,9 GB | `ACE Music - Start.vbs` (`/noweb` sin navegador), `- Close.vbs` (`acemusic.exe service stop`), `- Update.ps1` | 23765 (puente, LAN) → 23766 (127.0.0.1) | `acemusic` | `acemusic.exe --version`; última en GitHub `ACE-Music/ACE-Music-V1-Flash` | runtime propio: CPython 3.13 en `runtime\python`, venv por hash |
| ACE Step | Audio | git + uv (lanzadores) | 38,4 GB | 4 `Start*.vbs` (Turbo/XL × vLLM/PyTorch, con `ACESTEP_DIT` y `ACESTEP_LM_BACKEND`), `Close.ps1` (mata el árbol de `start_gradio_ui.bat`), `Update.ps1` (`git pull --autostash` + `uv sync --inexact`) | gradio (7860) | `acestep` | git `2e59c9d` (2026-12-14), `ace-step/ACE-Step-1.5`, con parches locales | 3.12.11, torch 2.7.1+cu128, triton-windows 3.3.1 |
| ComfyUI | Imagen | portable | 257,4 GB (python_embeded 6,0) | `ComfyUI.vbs` (oculto) / `ComfyUI - Terminal.vbs` (minimizado), `Close.ps1`, `Update.ps1` (`update\update.py` + `requirements.txt`) | 8188 (0.0.0.0) | `comfyui` | `ComfyUI\comfyui_version.py` (0.49.0) | `python_embeded`, torch 2.13.0+cu130, triton-windows 3.9.0, sage-attention |
| Unlimited SVG | Imagen | propio (venv suelto) | 11,7 GB | `Unlimited SVG.bat` (consola visible, abre el navegador); sin cierre | 7791 | — | — | 3.12.11, torch 2.6.0+cu124 |
| Llama-Swap | Texto | servidor de modelos | < 0,1 GB | `Llama-Swap.vbs`, `Close` (mata también todos los `llama-server` y Strata), `Unload` (también Ollama), `Update.ps1` (GitHub) | 8082 | `qwen4`, `bonsai` (en `config.yaml`) | `llama-swap.exe --version`; `mostlygeek/llama-swap` | — |
| Llama-CPP | Texto | motor (binarios) | 1,4 GB | lo lanza Llama-Swap; `Update.ps1` (build CUDA 12.4 de `ggml-org/llama.cpp`) | — | — | `llama-server.exe --version` (build bNNNN) | — |
| Llama-CPP (Bonsai) | Texto | motor (fork de PrismML) | 24,5 GB | `Bonsai.vbs` (router propio en 8081), `Close`, `Unload`, `Update.ps1` (versión que fija `PrismML-Eng/Bonsai-demo`) | 8081 | vía Llama-Swap | `bin\cuda\.llama_release` (`prism-b12368-cefef7c`, CUDA 13.3) | venv 3.11.9 (solo para bajar modelos) |
| Strata | Texto | motor (lo lanza Llama-Swap) | 0,2 GB + 0,8 GB de packs | perfiles `qwen4-shared.json`, `qwen4-code64k.json` | — | `qwen4` | carpeta `terminal\<versión>` (0.1.78), `current` es un junction | Python propio en `terminal\current\python` |
| Ollama | (se quita) | servidor de modelos | 2,4 GB | `Ollama.vbs`, `Close`, `Unload`, `Update.ps1` (GitHub), `Añadir modelo.ps1` (enlace duro al .gguf) | 11434 (0.0.0.0) | — | `ollama.exe --version` | — |
| Open WebUI | Texto | venv (pip) | 3,0 GB | `OpenWebUI.vbs`, `Close`, `Update.ps1` (pip + parche `/tmp`), `Rebuild venv.ps1` | 8093 | — | paquete `open_webui` (0.14.2) | 3.11.9 (Python del sistema), torch 2.13.0 (CPU) |
| Modelos LLM | Modelos\Texto | datos | 101,5 GB | — | — | — | — | — |
| Caché de Hugging Face | Modelos\HuggingFace | datos (`HF_HOME`) | 1,6 GB | — | — | — | — | — |
| Echo | Texto | git + uv (Electron + núcleo Python) | 6,8 GB | `Echo.vbs` / `Echo Close.vbs` (Electron con `--quit`) | — | cliente | git | núcleo 3.12.11, torch 2.14.1+cu130 |
| Radio Slop | Audio | git + uv | 14,2 GB | `Radio Slop.vbs` (emitir + producir), `Close` | 8088, 8089 | cliente | git | 3.12.11 |
| Anyone | Texto | git + uv (aparcado) | 0,2 GB | `Anyone Worker.vbs`, `Close` | 8098 (traductor) | cliente | git | 3.13.13 |
| GPU Swap | (absorbido el 2026-12-19) | git + uv | < 0,1 GB | `GPU Swap.vbs` (arranca con Windows), `Close`, `Pausa` | 8095 | — | git | 3.12.11 |
| Pruebas | no se traslada | carpeta | 19,7 GB | — | — | — | — | varios |

**Caché de Hugging Face** (1,5 GB): `all-MiniLM-L6-v2` (Open WebUI), `Paradee-8M` (Echo), `MioCodec-25Hz-24kHz`,
`granite-embedding-small-english-r2`, y dos restos vacíos (`parakeet-tdt-0.6b-v3-onnx`, `Ternary-Bonsai-2.5-27B-GGUF`).
El entorno y la copia de Libra que tenía Radio Slop (`data\tts`) se borraron el 2026-12-19: usa la voz de K-Lab.

**STT y TTS** no son programas aparte: son los modelos de Echo (`Echo\models`: TTS **Libra**, STT **Parakeet v3**,
**embeddinggemma**), con rutas relativas a Echo. Las pruebas de otros TTS (VelvetVoice, ZONOS3) están en `Pruebas`.

**Total: unos 527 GB.** Lo más grande: ComfyUI (257 GB), modelos LLM (101,5 GB), ACE Step (38,4 GB). Los modelos de
Ollama son enlaces duros a los .gguf de `Models` (se cuentan una vez; mover dentro de E: los conserva).

**`LLM\conversation-spill`** (22,8 GB): conversaciones de Strata volcadas de la RAM al disco, de un proceso ya
cerrado. Borrado el 2026-12-18 con el visto bueno del usuario; en K-Lab irá a `Cache\Strata`.

## Tipos (para los adaptadores)

| Tipo | Programas | Versión | Estado |
|---|---|---|---|
| Lanzadores `.vbs`/`.ps1` sobre un exe | ACE Music, Llama-Swap, Ollama, Bonsai | `<exe> --version` + release de GitHub | puerto |
| git + uv | ACE Step, Echo, Radio Slop, Anyone, GPU Swap | `git rev-parse` + remoto | proceso (línea de órdenes) y puerto |
| Portable con Python embebido | ComfyUI | archivo de versión | puerto 8188 |
| venv de pip | Open WebUI, Unlimited SVG | `dist-info` del paquete | puerto |
| Motor que lanza Llama-Swap | Llama-CPP, Strata | `--version` / carpeta | `GET 8082/running` |

## Lo que apunta a cada programa

### Rutas absolutas dentro de `ProjectAI` (se rompen al mover)

| Dónde | Apunta a | Qué hacer |
|---|---|---|
| `ComfyUI\ComfyUI - Close.ps1` | `*E:\ProjectAI\ComfyUI\*` en la línea de órdenes | cambiar por `$PSScriptRoot` |
| `ACE Step\Output` (junction) | `E:\ProjectAI\ACE Step\ACE Step\gradio_outputs` | rehacer el junction |
| `ACE Music\ACE Music\runtime\python\cpython-3.13-…` (junction) | `…\cpython-3.13.18-…` | rehacer el junction |
| `ACE Music\ACE Music\runtime\*\venv\pyvenv.cfg` | `home = E:\ProjectAI\ACE Music\…\runtime\python\…` | `acemusic setup` o editar `home` |
| `%USERPROFILE%\.config\acemusic\settings.json` | `models: E:\ProjectAI\ACE Music\ACE Music\models` | editar |
| `LLM\Open WebUI\venv` (`Scripts\*.exe`) | `#!"E:\ProjectAI\LLM\Open WebUI\venv\Scripts\python.exe"` | `Rebuild venv.ps1`, o lanzar con `python -m open_webui` |
| Venvs de uv (ACE Step, Echo, Radio Slop, Anyone, GPU Swap, Unlimited SVG, Bonsai) | sus `Scripts\*.exe` llevan la ruta del venv | `uv sync` (Unlimited SVG y Bonsai: rehacer con uv/pip) |
| `LLM\Strata\terminal\current` (junction) | `E:\ProjectAI\LLM\Strata\terminal\0.1.78` | rehacer el junction |
| `LLM\Strata\qwen4-shared.json`, `qwen4-code64k.json` | packs, modelos, `cwd`, tokenizer, logs | editar (copia antes) |
| Motor de Strata | está fuera, en `%LOCALAPPDATA%\Strata` (1,4 GB: `components`, y `install`, `launch`, `procs`, `runtime`, que cuelgan de la misma carpeta); los perfiles lo piden como `component:strata-q4-lite`. Ajustes y perfiles del usuario en `%APPDATA%\Strata` (9 KB) | a `Texto\Strata` con `STRATA_COMPONENTS_DIR` |
| Volcado de conversaciones de Strata | por defecto, junto a la carpeta `packs` (`LLM\conversation-spill`) | `--conversation-spill-dir` a `Cache\Strata` |
| `LLM\packs\…\compat-bf16.json` | `trunk40.gguf` | editar |
| `LLM\Llama-Swap\config.yaml` (fuera de git) | `llama-server.exe` de Llama-CPP y Bonsai, `Models`, modelos de Bonsai, Strata | editar (copia antes) |
| `LLM\Ollama\Ollama.ps1`, `Añadir modelo.ps1`, `Modelfile` | `E:\ProjectAI\LLM\Models\Ollama` y un .gguf | editar |
| `desktop.ini` de ACE Music, ACE Step, ComfyUI, LLM, Open WebUI, Radio Slop | su icono | editar (el de Open WebUI ya apunta mal: `E:\ProjectAI\Open WebUI`) |
| `ComfyUI\Input`, `Output` | enlaces **relativos** | nada |
| Echo `models` | relativas | nada |

### Desde otros programas propios

| Dónde | Apunta a |
|---|---|
| Radio Slop `radio\config.py` | Bonsai, `Llama-Swap.vbs`, `ACE Music\ACE Music`, `ACE Step\ACE Step` |
| Echo `core\echo\config.py` | `Llama-Swap.vbs` |
| Anyone `pc\llm.py`, `pc\traductor.py` | `Llama-Swap.vbs`, `Llama-CPP\llama-server.exe`, `Models\Traductores\Hy-MT2-30B…gguf` |
| K-Fitness `app\src\ia.rs` | `Llama-Swap.vbs` (constante: hace falta recompilar) |
| K-Fitness `scripts\voz.py` | `Radio Slop` (o `RADIO_SLOP`), `GPU Swap\src\gpuswap` |
| Comentarios y documentos (Echo, Radio Slop, GPU Swap, Anyone, pruebas de `Pruebas`) | rutas citadas, no se ejecutan |

### Desde Windows y otras herramientas

| Dónde | Apunta a |
|---|---|
| HKCU `Run` → `GPU Swap` | quitado el 2026-12-19 |
| Variable de usuario `HF_HOME` | `E:\ProjectAI\LLM\HuggingFace` |
| Variable de usuario `OLLAMA_MODELS` | `E:\ProjectAI\LLM\Models\Ollama` |
| K-Desktop `config.json` (17 rutas) | Start/Close de ACE Step (XL), ACE Music, ComfyUI, Open WebUI, Ollama, Llama-Swap, Radio Slop, Echo; Unload de Ollama, Llama-Swap y Bonsai; `GPU Swap - Pausa.vbs`; carpetas `ACE Step\Output`, `ACE Music\Output`, `ComfyUI\ComfyUI\input` y `output` |
| KobaNet | llega a los servicios del PC **por puerto** (WireGuard, 10.0.0.2): el traslado no le afecta si no cambian los puertos |
| Tareas programadas, servicios, accesos directos | ninguno |

## Riesgos que salen del inventario

- **La pila LLM es la que más referencias tiene** (Llama-Swap, Strata, Ollama, Radio Slop, Echo, Anyone, K-Fitness):
  confirma que va al final.
- **K-Fitness lleva la ruta de Llama-Swap compilada**: al trasladar Llama-Swap hay que recompilarlo, o mejor,
  sacar esa ruta a su configuración antes.
- **Open WebUI**: los `.exe` del venv llevan la ruta absoluta y el venv usa el Python del sistema (no es de uv).
- **ACE Music**: su runtime y su configuración de usuario guardan la ruta; `acemusic setup` puede rehacer el venv,
  pero hay que comprobar que no vuelve a bajar nada.
- **`ACE Step\ACE Step\.cache`** (triton/torchinductor) guarda rutas absolutas: es caché, se puede borrar y se
  rehace sola.
