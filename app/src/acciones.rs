//! Lanzar los lanzadores de cada programa (los suyos: K-Lab no arranca nada por su cuenta) y abrir webs y carpetas.

use std::os::windows::process::CommandExt;
use std::path::Path;
use std::process::Command;

use anyhow::{ensure, Context, Result, bail};
use klab_core::manifiesto::{Accion, Orden};

const CREATE_NEW_CONSOLE: u32 = 0x0000_0010;
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// `.vbs` con wscript (ya van sin ventana), `.ps1` con PowerShell sin ventana, `.bat` en su consola y `.exe` tal cual.
/// Las actualizaciones no pasan por aquí (actualizar.rs).
pub fn lanzar(carpeta: &Path, a: &Accion) -> Result<()> {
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
            c.creation_flags(CREATE_NO_WINDOW);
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

/// La consola de un programa: `datos\consolas\<id>.log` (y la de la vez anterior, `<id>.anterior.log`).
pub fn archivo_consola(datos: &Path, id: &str, anterior: bool) -> std::path::PathBuf {
    datos.join("consolas").join(if anterior { format!("{id}.anterior.log") } else { format!("{id}.log") })
}

/// Lo que ejecuta el lanzador, lanzado por K-Lab sin ventana y con la salida a su consola (un archivo: el programa
/// sigue aunque K-Lab se cierre). La consola anterior pasa a `.anterior.log`; si aún la tiene abierta un proceso de
/// la vez anterior, se escribe a continuación.
pub fn lanzar_con_consola(carpeta: &Path, o: &Orden, datos: &Path, id: &str, forma: &str) -> Result<u32> {
    use std::io::Write;
    let ruta = carpeta.join(&o.ejecutar);
    if !ruta.is_file() {
        bail!("no existe {}", ruta.display());
    }
    let log = archivo_consola(datos, id, false);
    std::fs::create_dir_all(log.parent().unwrap())?;
    if log.exists() {
        let anterior = archivo_consola(datos, id, true);
        let _ = std::fs::remove_file(&anterior);
        let _ = std::fs::rename(&log, &anterior);
    }
    let mut f = std::fs::OpenOptions::new().create(true).append(true).open(&log).with_context(|| format!("no se puede abrir {}", log.display()))?;
    let linea = std::iter::once(o.ejecutar.as_str()).chain(o.argumentos.iter().map(String::as_str)).collect::<Vec<_>>().join(" ");
    writeln!(f, "\u{1b}[2m── K-Lab arranca «{forma}»: {linea}\u{1b}[0m")?;
    let ext = ruta.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    // Los .bat y .cmd los lanza Rust con cmd.exe y comillas seguras; los .ps1, PowerShell.
    let mut c = match ext.as_str() {
        "exe" | "bat" | "cmd" => Command::new(&ruta),
        "ps1" => {
            let mut c = Command::new("powershell.exe");
            c.args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-File"]).arg(&ruta);
            c
        }
        _ => bail!("no sé ejecutar {} con consola", ruta.display()),
    };
    c.args(&o.argumentos)
        .current_dir(o.carpeta.as_ref().map_or_else(|| carpeta.to_path_buf(), |x| carpeta.join(x)))
        .env("PYTHONUNBUFFERED", "1")
        .env("PYTHONUTF8", "1");
    sin_python_ajeno(&mut c);
    c.envs(&o.entorno)
        .stdin(std::process::Stdio::null())
        .stdout(f.try_clone()?)
        .stderr(f)
        .creation_flags(CREATE_NO_WINDOW);
    let hijo = c.spawn().with_context(|| format!("no se pudo lanzar {}", ruta.display()))?;
    Ok(hijo.id())
}

/// Quita las variables de otro Python que K-Lab pueda haber heredado: con ellas, Strata busca sus paquetes donde no es.
pub fn sin_python_ajeno(c: &mut Command) {
    for v in ["PYTHONHOME", "PYTHONPATH", "__PYVENV_LAUNCHER__", "VIRTUAL_ENV", "UV_INTERNAL__PYTHONHOME", "UV_RUN_RECURSION_DEPTH"] {
        c.env_remove(v);
    }
}

/// Termina unos procesos y lo que cuelga de ellos (`taskkill /T /F`).
pub fn terminar(pids: &[u32]) -> Result<()> {
    let mut c = Command::new("taskkill.exe");
    c.args(["/T", "/F"]);
    for p in pids {
        c.arg("/PID").arg(p.to_string());
    }
    let salida = c.creation_flags(CREATE_NO_WINDOW).output().context("no se pudo ejecutar taskkill")?;
    // Con /T, un hijo que ya terminó con su padre da error aunque todo haya ido bien: basta con que no quede ninguno.
    if !salida.status.success() && salida.stdout.is_empty() {
        bail!("taskkill: {}", String::from_utf8_lossy(&salida.stderr).trim());
    }
    Ok(())
}

/// Una web en el navegador de siempre, si de verdad es una web. El Explorador se lía con las direcciones con comas o
/// parámetros: esto es lo que usa Windows para las suyas.
pub fn abrir_web(url: &tauri::Url) -> Result<()> {
    ensure!(matches!(url.scheme(), "http" | "https"), "no es una web: {url}");
    Command::new("rundll32.exe").arg("url.dll,FileProtocolHandler").arg(url.as_str()).spawn().with_context(|| format!("no se pudo abrir {url}"))?;
    Ok(())
}

/// Una web en el navegador de siempre, o una carpeta en el Explorador.
pub fn abrir(destino: &str) -> Result<()> {
    Command::new("explorer.exe").arg(destino).spawn().with_context(|| format!("no se pudo abrir {destino}"))?;
    Ok(())
}
