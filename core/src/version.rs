//! La versión instalada de un programa, según su tipo (`version` en el manifiesto). No mira si hay otra más nueva.

use std::os::windows::process::CommandExt;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail};
use serde::Serialize;

use crate::dependencias::Entorno;
use crate::manifiesto::{Programa, Version};
use crate::rutas::Raiz;

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Instalada {
    /// `0.14.2`, `v0.49.0+28`...
    pub version: String,
    /// Lo demás que se sabe: el commit, la rama.
    pub detalle: String,
    /// `2026-12-18`, si se sabe.
    pub fecha: Option<String>,
    /// De dónde viene (el remoto de git), sin credenciales.
    pub origen: Option<String>,
}

/// Ejecuta algo sin ventana y devuelve si ha ido bien y lo que escribe (salida y errores); si tarda demasiado, lo
/// termina.
pub fn salida(exe: &Path, args: &[&str], carpeta: &Path) -> Result<(bool, String)> {
    fn leer(t: Option<impl std::io::Read + Send + 'static>) -> std::thread::JoinHandle<Vec<u8>> {
        std::thread::spawn(move || {
            let mut b = Vec::new();
            if let Some(mut t) = t {
                let _ = t.read_to_end(&mut b);
            }
            b
        })
    }
    let mut h = Command::new(exe)
        .args(args)
        .current_dir(carpeta)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .creation_flags(0x0800_0000)
        .spawn()
        .with_context(|| format!("no se pudo ejecutar {}", exe.display()))?;
    let (o, e) = (leer(h.stdout.take()), leer(h.stderr.take()));
    let fin = Instant::now() + Duration::from_secs(20);
    let bien = loop {
        if let Some(s) = h.try_wait()? {
            break s.success();
        }
        if Instant::now() > fin {
            let _ = h.kill();
            bail!("{} no responde", exe.display());
        }
        std::thread::sleep(Duration::from_millis(15));
    };
    let mut b = o.join().unwrap_or_default();
    b.extend(e.join().unwrap_or_default());
    Ok((bien, String::from_utf8_lossy(&b).trim().to_string()))
}

/// Cómo se llama un programa según su ejecutable («Google Chrome»); si no lo dice, el nombre del archivo.
pub fn descripcion(exe: &str) -> String {
    use std::collections::HashMap;
    use std::sync::{LazyLock, Mutex};
    static VISTOS: LazyLock<Mutex<HashMap<String, String>>> = LazyLock::new(Default::default);
    let mut v = VISTOS.lock().unwrap();
    if let Some(d) = v.get(exe) {
        return d.clone();
    }
    let d = leer_descripcion(exe).unwrap_or_else(|| Path::new(exe).file_stem().unwrap_or_default().to_string_lossy().into_owned());
    v.insert(exe.into(), d.clone());
    d
}

fn leer_descripcion(exe: &str) -> Option<String> {
    use windows_sys::Win32::Storage::FileSystem::{GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW};
    let w = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
    let ruta = w(exe);
    // SAFETY: textos terminados en cero y un búfer del tamaño que pide Windows; lo que devuelve apunta dentro de él.
    unsafe {
        let n = GetFileVersionInfoSizeW(ruta.as_ptr(), std::ptr::null_mut());
        if n == 0 {
            return None;
        }
        let mut buf = vec![0u8; n as usize];
        if GetFileVersionInfoW(ruta.as_ptr(), 0, n, buf.as_mut_ptr().cast()) == 0 {
            return None;
        }
        let (mut p, mut l) = (std::ptr::null_mut(), 0u32);
        if VerQueryValueW(buf.as_ptr().cast(), w("\\VarFileInfo\\Translation").as_ptr(), &mut p, &mut l) == 0 || l < 4 {
            return None;
        }
        let idioma = std::slice::from_raw_parts(p.cast::<u16>(), 2);
        let clave = w(&format!("\\StringFileInfo\\{:04X}{:04X}\\FileDescription", idioma[0], idioma[1]));
        if VerQueryValueW(buf.as_ptr().cast(), clave.as_ptr(), &mut p, &mut l) == 0 || l == 0 {
            return None;
        }
        let t = String::from_utf16_lossy(std::slice::from_raw_parts(p.cast::<u16>(), l as usize));
        Some(t.trim_end_matches('\0').trim().to_string()).filter(|t| !t.is_empty())
    }
}

/// `v0.49.0-28-gc4af008f7` → `v0.49.0+28` (28 commits después de la etiqueta).
fn etiqueta(d: &str) -> String {
    let mut p = d.rsplitn(3, '-');
    match (p.next(), p.next(), p.next()) {
        (Some(g), Some(n), Some(t)) if g.starts_with('g') && n.chars().all(|c| c.is_ascii_digit()) => {
            if n == "0" { t.into() } else { format!("{t}+{n}") }
        }
        _ => d.into(),
    }
}

/// Un remoto puede llevar usuario y clave (`https://usuario:clave@sitio/...`): no se enseñan.
fn sin_credenciales(url: &str) -> String {
    match url.split_once("://").and_then(|(p, r)| r.split_once('/').map(|(h, c)| (p, h, c))) {
        Some((p, h, c)) => format!("{p}://{}/{c}", h.rsplit('@').next().unwrap_or(h)),
        None => url.into(),
    }
}

fn git(carpeta: &Path) -> Result<Instalada> {
    if !carpeta.join(".git").exists() {
        bail!("{} no es un repo de git", carpeta.display());
    }
    let g = |args: &[&str]| -> Result<String> {
        let (bien, s) = salida(Path::new("git"), args, carpeta)?;
        if !bien {
            bail!("git: {}", s.lines().next().unwrap_or("falló"));
        }
        Ok(s)
    };
    let log = g(&["log", "-1", "--format=%h|%cs"])?;
    let (commit, fecha) = log.split_once('|').unwrap_or((&log, ""));
    let version = g(&["describe", "--tags", "--long"]).map_or_else(|_| commit.to_string(), |d| etiqueta(&d));
    let rama = g(&["branch", "--show-current"]).unwrap_or_default();
    let detalle = [if version == commit { "" } else { commit }, &rama].into_iter().filter(|x| !x.is_empty()).collect::<Vec<_>>().join(" · ");
    Ok(Instalada {
        version,
        detalle,
        fecha: Some(fecha.to_string()).filter(|f| !f.is_empty()),
        origen: g(&["remote", "get-url", "origin"]).ok().map(|u| sin_credenciales(&u)),
    })
}

/// `None` si el manifiesto no dice cómo saberla.
pub fn instalada(p: &Programa, r: &Raiz, entornos: &[Entorno]) -> Result<Option<Instalada>> {
    let carpeta = p.carpeta(r);
    let Some(v) = &p.version else { return Ok(None) };
    Ok(Some(match v {
        Version::Git { ruta } => git(&carpeta.join(ruta))?,
        Version::Exe { ruta, patron } => {
            let exe = carpeta.join(ruta);
            let (_, s) = salida(&exe, &["--version"], exe.parent().unwrap_or(&carpeta))?;
            let re = regex::Regex::new(patron).context("el patrón de la versión no es válido")?;
            let m = re.captures(&s).with_context(|| format!("no se encuentra la versión en lo que dice {ruta}"))?;
            let detalle = s.lines().find(|l| re.is_match(l)).unwrap_or_default().trim().to_string();
            Instalada { version: m.get(1).or(m.get(0)).map_or("", |x| x.as_str()).into(), detalle, ..Default::default() }
        }
        Version::Paquete { nombre } => {
            let n = crate::dependencias::normal(nombre);
            let pq = entornos.iter().flat_map(|e| &e.paquetes).find(|x| x.nombre == n).with_context(|| format!("no está el paquete {nombre}"))?;
            Instalada { version: pq.version.clone(), detalle: format!("paquete {nombre}"), ..Default::default() }
        }
        Version::Enlace { ruta, activo } => {
            let puesta = activo.as_ref().and_then(|a| serde_json::from_slice::<serde_json::Value>(&std::fs::read(carpeta.join(a)).ok()?).ok()?["version"].as_str().map(str::to_string));
            if let Some(version) = puesta {
                return Ok(Some(Instalada { version, ..Default::default() }));
            }
            let d = junction::get_target(carpeta.join(ruta)).with_context(|| format!("{ruta} no es un enlace"))?;
            Instalada { version: d.file_name().unwrap_or_default().to_string_lossy().into_owned(), ..Default::default() }
        }
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn etiquetas_y_remotos() {
        assert_eq!(etiqueta("v0.49.0-28-gc4af008f7"), "v0.49.0+28");
        assert_eq!(etiqueta("v1.0-rc-0-gabc"), "v1.0-rc");
        assert_eq!(etiqueta("c4af008"), "c4af008");
        assert_eq!(sin_credenciales("https://yo:clave@sitio.es/a/b.git"), "https://sitio.es/a/b.git");
        assert_eq!(sin_credenciales("https://sitio.es/a@b"), "https://sitio.es/a@b");
    }
}
