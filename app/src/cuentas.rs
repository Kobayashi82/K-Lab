//! Las cuentas: la clave (token) de Hugging Face, GitHub y Civitai. Con ellas se ven y se bajan los modelos que piden
//! aceptar condiciones y hay muchas más consultas.
//!
//! La de Hugging Face va donde la leen todas sus herramientas (`HF_HOME\token`), tal cual, como la deja `hf auth login`.
//! Las otras, en `datos\cuentas.json`, cifradas por Windows para este usuario. Una clave solo se guarda si la web la da por
//! buena, nunca se devuelve a la interfaz y solo se manda a la web de la que es.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{OnceLock, RwLock};

use anyhow::{Context, Result, bail, ensure};
use base64::{Engine, engine::general_purpose::STANDARD};
use serde::Serialize;
use serde_json::Value;

pub const HF: &str = "huggingface";
pub const GITHUB: &str = "github";
pub const CIVITAI: &str = "civitai";

struct Web {
    id: &'static str,
    /// A quién se le manda la clave: ese servidor y ningún otro.
    servidor: &'static str,
    /// Dónde se pregunta de quién es.
    quien: &'static str,
}

const WEBS: &[Web] = &[
    Web { id: HF, servidor: "huggingface.co", quien: "https://huggingface.co/api/whoami-v2" },
    Web { id: GITHUB, servidor: "api.github.com", quien: "https://api.github.com/user" },
    Web { id: CIVITAI, servidor: "civitai.com", quien: "https://civitai.com/api/v1/me" },
];

/// Lo que ve la interfaz.
#[derive(Clone, Default, Serialize)]
pub struct Cuenta {
    pub id: String,
    pub hay: bool,
    pub usuario: Option<String>,
    /// De Hugging Face: qué deja hacer (`read`, `write`, `fineGrained`).
    pub permiso: Option<String>,
    /// La web ya no la acepta, o no se ha podido preguntar.
    pub error: Option<String>,
}

struct Todo {
    archivo_hf: PathBuf,
    archivo: PathBuf,
    claves: BTreeMap<&'static str, String>,
    /// Las que su web ha rechazado: no se mandan más.
    malas: Vec<&'static str>,
}

static TODO: OnceLock<RwLock<Todo>> = OnceLock::new();

fn web(id: &str) -> Result<&'static Web> {
    WEBS.iter().find(|w| w.id == id).context("no existe esa cuenta")
}

/// Cifra o descifra con la clave que Windows guarda para este usuario.
fn windows(datos: &[u8], cifrar: bool) -> Result<Vec<u8>> {
    use windows::Win32::Foundation::{HLOCAL, LocalFree};
    use windows::Win32::Security::Cryptography::{CRYPT_INTEGER_BLOB, CryptProtectData, CryptUnprotectData};
    let mut copia = datos.to_vec();
    let entra = CRYPT_INTEGER_BLOB { cbData: copia.len() as u32, pbData: copia.as_mut_ptr() };
    let mut sale = CRYPT_INTEGER_BLOB::default();
    // SAFETY: `entra` apunta a `copia`, que vive hasta el final; Windows reserva `sale` y aquí se copia y se libera.
    unsafe {
        if cifrar { CryptProtectData(&entra, None, None, None, None, 0, &mut sale) } else { CryptUnprotectData(&entra, None, None, None, None, 0, &mut sale) }.context("Windows no ha podido con la clave")?;
        let v = std::slice::from_raw_parts(sale.pbData, sale.cbData as usize).to_vec();
        LocalFree(Some(HLOCAL(sale.pbData.cast())));
        Ok(v)
    }
}

fn leer_cifradas(archivo: &Path) -> BTreeMap<&'static str, String> {
    let v: BTreeMap<String, String> = std::fs::read(archivo).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    v.into_iter().filter_map(|(k, x)| Some((web(&k).ok()?.id, String::from_utf8(windows(&STANDARD.decode(x).ok()?, false).ok()?).ok()?))).collect()
}

/// Al arrancar.
pub fn cargar(datos: &Path, raiz: &Path) {
    let casa = std::env::var_os("HF_HOME").map_or_else(|| raiz.join("Modelos").join("HuggingFace"), PathBuf::from);
    let (archivo_hf, archivo) = (casa.join("token"), datos.join("cuentas.json"));
    let mut claves = leer_cifradas(&archivo);
    if let Some(t) = std::fs::read_to_string(&archivo_hf).ok().map(|t| t.trim().to_string()).filter(|t| !t.is_empty()) {
        claves.insert(HF, t);
    }
    let _ = TODO.set(RwLock::new(Todo { archivo_hf, archivo, claves, malas: vec![] }));
}

/// La clave de una web, si la hay y no la ha rechazado.
pub fn token(id: &str) -> Option<String> {
    let t = TODO.get()?.read().unwrap();
    t.claves.get(id).filter(|_| !t.malas.contains(&id)).cloned()
}

pub fn hay(id: &str) -> bool {
    token(id).is_some()
}

/// La web a la que va una dirección y su clave.
pub fn para(url: &str) -> Option<(&'static str, String)> {
    let servidor = url.strip_prefix("https://")?.split('/').next()?;
    let w = WEBS.iter().find(|w| w.servidor == servidor)?;
    Some((w.id, token(w.id)?))
}

/// Su web no la acepta: se sigue sin ella hasta que se cambie.
pub fn rechazada(id: &'static str) {
    if let Some(t) = TODO.get() {
        let mut t = t.write().unwrap();
        if !t.malas.contains(&id) {
            t.malas.push(id);
        }
    }
}

/// De quién es una clave, según su web. `None`: no la acepta.
fn quien(w: &Web, clave: &str) -> Result<Option<(String, Option<String>)>> {
    let mut r = crate::novedades::agente(20).get(w.quien).header("Authorization", format!("Bearer {clave}")).call().with_context(|| format!("no se pudo preguntar a {}", w.servidor))?;
    match r.status().as_u16() {
        200 => {}
        401 | 403 => return Ok(None),
        s => bail!("{} ha respondido {s}", w.servidor),
    }
    let v: Value = r.body_mut().read_json()?;
    let nombre = ["name", "login", "username"].iter().filter(|k| w.id != GITHUB || **k == "login").find_map(|k| v[*k].as_str()).unwrap_or("?");
    Ok(Some((nombre.into(), v.pointer("/auth/accessToken/role").and_then(Value::as_str).map(str::to_string))))
}

/// Cómo está cada una. Pregunta a su web.
pub fn ver() -> Vec<Cuenta> {
    let Some(todo) = TODO.get() else { return Vec::new() };
    WEBS.iter()
        .map(|w| {
            let Some(clave) = todo.read().unwrap().claves.get(w.id).cloned() else { return Cuenta { id: w.id.into(), ..Default::default() } };
            let mut c = Cuenta { id: w.id.into(), hay: true, ..Default::default() };
            match quien(w, &clave) {
                Ok(Some((u, p))) => {
                    (c.usuario, c.permiso) = (Some(u), p);
                    todo.write().unwrap().malas.retain(|m| *m != w.id);
                }
                Ok(None) => {
                    c.error = Some("Ya no vale: caducó o se borró en su web".into());
                    rechazada(w.id);
                }
                Err(e) => c.error = Some(format!("{e:#}")),
            }
            c
        })
        .collect()
}

fn guardar(t: &Todo) -> Result<()> {
    let v: BTreeMap<&str, String> = t.claves.iter().filter(|(k, _)| **k != HF).map(|(k, x)| Ok((*k, STANDARD.encode(windows(x.as_bytes(), true)?)))).collect::<Result<_>>()?;
    let tmp = t.archivo.with_extension("json.tmp");
    std::fs::write(&tmp, serde_json::to_vec_pretty(&v)?)?;
    std::fs::rename(&tmp, &t.archivo).context("no se pudo guardar la clave")
}

/// Pone la clave de una web, si la web la acepta.
pub fn poner(id: &str, clave: &str) -> Result<()> {
    let w = web(id)?;
    let clave = clave.trim();
    ensure!((8..=512).contains(&clave.len()) && clave.chars().all(|c| c.is_ascii_graphic() && c != '"' && c != '\\'), "eso no parece una clave");
    ensure!(quien(w, clave)?.is_some(), "{} no acepta esa clave", w.servidor);
    let mut t = TODO.get().context("aún no se han leído las cuentas")?.write().unwrap();
    if w.id == HF {
        std::fs::create_dir_all(t.archivo_hf.parent().unwrap_or(Path::new(".")))?;
        std::fs::write(&t.archivo_hf, clave).with_context(|| format!("no se pudo escribir {}", t.archivo_hf.display()))?;
    }
    t.claves.insert(w.id, clave.into());
    t.malas.retain(|m| *m != w.id);
    guardar(&t)
}

pub fn quitar(id: &str) -> Result<()> {
    let w = web(id)?;
    let mut t = TODO.get().context("aún no se han leído las cuentas")?.write().unwrap();
    if w.id == HF && t.archivo_hf.is_file() {
        std::fs::remove_file(&t.archivo_hf).with_context(|| format!("no se pudo quitar {}", t.archivo_hf.display()))?;
    }
    t.claves.remove(w.id);
    t.malas.retain(|m| *m != w.id);
    guardar(&t)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_cifra_y_descifra() {
        let c = windows(b"secreta", true).unwrap();
        assert!(!c.windows(7).any(|x| x == b"secreta"));
        assert_eq!(windows(&c, false).unwrap(), b"secreta");
    }

    #[test]
    fn cada_clave_solo_a_su_web() {
        let t = tempfile::tempdir().unwrap();
        // Sin HF_HOME de verdad: la clave de las pruebas no puede ser la del usuario.
        let _ = TODO.set(RwLock::new(Todo { archivo_hf: t.path().join("token"), archivo: t.path().join("cuentas.json"), claves: [(HF, "x".to_string())].into(), malas: vec![] }));
        assert_eq!(para("https://huggingface.co/api/models/a/b").map(|x| x.0), Some(HF));
        for u in ["http://huggingface.co/a", "https://huggingface.co.malo.es/a", "https://malo.es/huggingface.co", "https://api.github.com/user"] {
            assert!(para(u).is_none(), "{u}");
        }
        rechazada(HF);
        assert!(para("https://huggingface.co/a").is_none());
    }
}
