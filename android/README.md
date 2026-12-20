# K-Lab para Android

La web de K-Lab como app: una ventana con la página dentro, sin nada que configurar.

- **En casa entra directa al PC**, por HTTPS; fuera, por la dirección del VPS, con su inicio de sesión. Al abrirse prueba
  la de casa y, si no contesta, usa la otra. Al salir de casa cambia sola y sigue en la misma página; al volver, la
  próxima vez que se abra o tras diez minutos sin usarla.
- **Dentro de la app** se quedan el dominio y sus subdominios (el inicio de sesión, las webs de los programas) y la red de
  casa. Lo demás, en el navegador.
- **Atrás** cierra el menú o el diálogo abierto, vuelve a la página anterior y, sin nada detrás, sale.
- **Tirar hacia abajo** recarga.
- Sin red, o con el PC apagado, sale una pantalla con **Reintentar**; cuando vuelve la red, entra sola.
- **El micrófono**, para las páginas del dominio que lo piden; la primera vez pregunta Android. La cámara, nunca.

El código está en `src/net/kobayashi82/klab/MainActivity.java`, y lo que la web sabe de la app, en `ui/src/movil.ts`.

## Compilar

Hace falta el JDK (17 o 21, `JAVA_HOME`) y el SDK de Android (`ANDROID_HOME`) con `platforms\android-34` y
`build-tools\36.0.0`. No usa Gradle.

1. Copia `direcciones.ejemplo.json` a `direcciones.json` y pon las tuyas. `casa` puede ir vacía.
2. Compila:

```powershell
powershell -ExecutionPolicy Bypass -File android\compilar.ps1             # android\dist\K-Lab-<versión>.apk
powershell -ExecutionPolicy Bypass -File android\compilar.ps1 -Publicar   # y la deja en K-Lab para descargarla
```

Para una versión nueva, sube `$Version` al principio de `compilar.ps1`.

**La firma** (`keystore\klab.jks` y su contraseña, al lado) se crea la primera vez y no va al repo. Guárdala: sin ella no se
puede actualizar la app instalada, habría que desinstalarla.

## Instalarla

Desde el móvil, en la web de K-Lab: **Ajustes → Acceso → App de Android**. Cuando hay una versión nueva, la app lo dice al
abrirse.
