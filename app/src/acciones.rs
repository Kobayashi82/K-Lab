//! Lanzar los lanzadores de cada programa (los suyos: K-Lab no arranca nada por su cuenta) y abrir webs y carpetas.

use std::os::windows::process::CommandExt;
use std::path::Path;
use std::process::Command;

use anyhow::{Context, Result, bail};
use klab_core::manifiesto::Accion;

const CREATE_NEW_CONSOLE: u32 = 0x0000_0010;
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// `.vbs` con wscript (ya van sin ventana), `.ps1` con PowerShell, `.bat` en su consola y `.exe` tal cual. Las
/// actualizaciones y los `.bat` se ven (piden Enter al acabar); un `.ps1` que no es actualización va sin ventana.
pub fn lanzar(carpeta: &Path, a: &Accion, visible: bool) -> Result<()> {
    let ruta = carpeta.join(&a.lanzador);
    if !ruta.is_file() {
        bail!("no existe {}", ruta.display());
    }
    let ext = ruta.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    let mut c = match ext.as_str() {
        "vbs" => {
            let mut c = Command::new("wscript.exe");
            c.arg(&ruta);
            c
        }
        "ps1" => {
            let mut c = Command::new("powershell.exe");
            c.args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-File"]).arg(&ruta);
            c.creation_flags(if visible { CREATE_NEW_CONSOLE } else { CREATE_NO_WINDOW });
            c
        }
        "bat" | "cmd" => {
            let mut c = Command::new("cmd.exe");
            c.arg("/c").arg(&ruta);
            c.creation_flags(CREATE_NEW_CONSOLE);
            c
        }
        "exe" => Command::new(&ruta),
        _ => bail!("no sé lanzar {}", ruta.display()),
    };
    c.args(&a.argumentos).current_dir(carpeta);
    // No se espera: el lanzador sigue solo (y algunos esperan a que el programa termine).
    c.spawn().with_context(|| format!("no se pudo lanzar {}", ruta.display()))?;
    Ok(())
}

/// Una web en el navegador de siempre, o una carpeta en el Explorador.
pub fn abrir(destino: &str) -> Result<()> {
    Command::new("explorer.exe").arg(destino).spawn().with_context(|| format!("no se pudo abrir {destino}"))?;
    Ok(())
}
