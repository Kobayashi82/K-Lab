# Comandos

Para un acceso directo, K-Desktop o la consola. No abren la ventana: si algo no puede ser, lo dice una notificación. Si K-Lab
está cerrado, se abre oculto y lo hace.

```
K-Lab.exe <nombre> [--temporal[=minutos] | --fijo] [--cerrar | --alternar]
```

El nombre es el de un programa (`radio-slop`, o `Radio Slop`; el id es el nombre de su manifiesto) o el de un modelo de
Llama-Swap o su alias (`traductor`).

| Orden | Con un programa | Con un modelo |
|---|---|---|
| sin nada | Lo abre y se queda abierto, también si ya lo había abierto K-Lab por una petición | Lo carga; se descarga a su hora |
| `--temporal` | Se cierra tras un rato sin uso, el de su ficha o el general | Igual que sin nada |
| `--temporal=60` | Se cierra tras 60 minutos sin uso, solo esta vez | Igual que sin nada |
| `--fijo` | Igual que sin nada | No se descarga por no usarse; sí, si hace falta su sitio |
| `--cerrar` | Lo cierra | Lo descarga |
| `--alternar` | Lo abre o, si está abierto, lo cierra | Lo carga o lo descarga |

`--temporal` vale para los motores de voz, Llama-Swap y ComfyUI: de los demás, K-Lab no sabe cuándo se usan, y se quedan abiertos.

Sin nombre:

- `--pausa`, `--pausa=30`: pausa los turnos de la gráfica (30 minutos) o, si lo estaban, los reanuda.
- `--liberar`: descarga de la gráfica los modelos que nadie esté usando.
- `--oculto`: abre K-Lab sin la ventana.
