# K-Lab por dentro

Lo que K-Lab hace consigo mismo. Todo va en `datos\`, fuera de git.

## Su registro

`datos\consolas\k-lab.log` (al pasar de 1 MB empieza otro; el anterior queda en `k-lab.anterior.log`). Se ve en Ajustes, en
«K-Lab». Ahí queda lo que falla: también los fallos de la interfaz, en el PC o en el móvil, y los del propio programa, con la
línea en que han ocurrido. En el código se apunta con `apunta!` (`core/src/diario.rs`), nunca con `eprintln!`: el exe no
tiene consola y se perdería.

## Sus archivos

Se leen y se escriben con `core/src/guardado.rs`:

- **Al escribir**, primero a un archivo aparte y, cuando está en el disco, se cambia por el de antes. Un apagón no lo deja a medias.
- **Al leer uno dañado**, no se empieza de cero encima: se aparta como `<nombre>.<fecha>.roto`, se repone la última copia buena y sale
  un aviso.
- **Una copia al día** en `datos\respaldo\<día>`, de las 10 últimas: los datos de K-Lab, los de la gráfica y las pruebas y los
  resultados del Sandbox (los `.json`, sin las imágenes ni los audios). Para volver a una, se cierra K-Lab y se copia encima.

## Sus avisos

`core/src/avisos.rs`: uno por tema, que se pone cuando algo va mal y se quita solo al arreglarse. Salen en el Resumen, con los
demás. Los hay del certificado, de los puertos ocupados, de la copia diaria, de los archivos dañados, de una dirección que no es de
K-Lab y de los fallos del programa.

## Si algo falla

- **Un puerto ocupado** (el 7120, el 443, el 8082 o el 8095) no impide que arranque: lo dice y sigue probando.
- **Los hilos que vigilan** siguen aunque una vuelta falle (`aguantar`, en `app/src/hilos.rs`), y lo que se marca como «en marcha» se
  desmarca pase lo que pase (`al_salir`).
- **Si no puede arrancar**, lo dice en una ventana de Windows.
- **Al cambiar de versión**, las páginas que seguían abiertas lo notan y ofrecen recargar.

## Con el PC muy cargado

La interfaz pide cada 3 s una foto de todo. Repasar los procesos de Windows es lo que más tarda, y con el PC a tope (una
actualización, por ejemplo) pasaba de 20 ms a varios segundos. Para que no parezca que K-Lab no responde:

- **Va con un punto más de prioridad** (`con_prioridad`, en `app/src/main.rs`). Lo que abre no la hereda.
- **La foto no se hace esperar** (`app/src/pronta.rs`): si en 2,5 s no hay una nueva se da la última, y `hace_s` dice de cuándo es. A partir
  de 15 s, la interfaz lo enseña. Queda en el registro, una vez por minuto como mucho.
- **Un fallo suelto no es quedarse sin conexión** (`ui/src/estado.tsx`): se reintenta cada segundo y solo se dice si dura 8 s. En la
  ventana del PC, al volver, queda en el registro cuánto ha durado y por qué.

## Quién puede entrar

En la red de casa no se pide contraseña (decisión del usuario). Lo que sí se evita es que una página cualquiera, abierta en el
navegador, le dé órdenes a K-Lab por detrás (`app/src/puerta.rs`):

- **La web (7120)** solo atiende por una IP, `localhost`, un nombre de la red de casa, o la dirección de fuera puesta en Ajustes y
  sus subdominios (y `home.<dominio>`). Por otro nombre responde 403 y lo dice en los avisos.
- **Los turnos (8095) y los modelos (8082)** rechazan lo que manda la página de otro sitio (`Origin`). Los programas no llevan
  `Origin`, y las aplicaciones de escritorio llevan uno propio (`vscode-webview://`): siguen igual.

## Lo que hace para otros programas

Los turnos (8095) y los modelos (8082) son para cualquiera. Además, para los que generan con ComfyUI (K-Studio), dos órdenes de la
web, `POST http://127.0.0.1:7120/api/<orden>` en JSON:

- `comfyui_abrir`: lo abre si no lo está y no responde hasta que se puede usar. Se cierra solo a los minutos de no usarse, así que
  quien lo use no debe dejar una conexión abierta con él mientras no genera.
- `comfyui_flujo` con `{"ruta": "Flux 2\\T2I.json"}`: ese flujo de su carpeta en el formato que se lanza. Lo convierte la propia
  web de ComfyUI en una ventana oculta, que es lo único que acierta con los subgrafos y los nodos de otros; tarda unos segundos.
