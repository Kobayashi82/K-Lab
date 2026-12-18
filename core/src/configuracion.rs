//! Ver y cambiar los archivos de configuración que dice el manifiesto de cada programa. Antes de guardar se comprueba
//! que el archivo se entiende y que nadie lo ha cambiado mientras, y se guarda una copia del que había.

use std::path::Path;

use anyhow::{Context, Result, anyhow, bail, ensure};
use serde::Serialize;

use crate::atributos::{atributos, poner_atributos};

const MAXIMO: u64 = 2 * 1024 * 1024;
/// Las copias que se guardan de cada archivo.
const COPIAS: usize = 30;
const BOM: &str = "\u{feff}";

#[derive(Debug, Serialize)]
pub struct Archivo {
    pub texto: String,
    /// Cambia cuando cambia el archivo: se devuelve al guardar.
    pub marca: String,
    pub formato: String,
    /// De la más nueva a la más vieja (el nombre lleva la fecha).
    pub copias: Vec<String>,
}

/// FNV-1a: solo para saber si ha cambiado.
fn marca(b: &[u8]) -> String {
    format!("{:x}-{:016x}", b.len(), b.iter().fold(0xcbf2_9ce4_8422_2325u64, |h, x| (h ^ *x as u64).wrapping_mul(0x100_0000_01b3)))
}

fn formato(ruta: &Path) -> String {
    let n = ruta.file_name().unwrap_or_default().to_string_lossy().to_lowercase();
    match n.rsplit_once('.').map(|(_, e)| e) {
        Some("yml") => "yaml".into(),
        e => e.unwrap_or_default().into(),
    }
}

fn comprobar(formato: &str, t: &str) -> Result<()> {
    match formato {
        "json" => serde_json::from_str::<serde_json::Value>(t).map(|_| ()).map_err(|e| anyhow!("no es JSON válido: {e}")),
        "toml" => toml::from_str::<toml::Table>(t).map(|_| ()).map_err(|e| anyhow!("no es TOML válido: {e}")),
        "yaml" => serde_yaml_ng::from_str::<serde_yaml_ng::Value>(t).map(|_| ()).map_err(|e| anyhow!("no es YAML válido: {e}")),
        _ => Ok(()),
    }
}

fn bytes(ruta: &Path) -> Result<Vec<u8>> {
    let n = std::fs::metadata(ruta).with_context(|| format!("no se puede leer {}", ruta.display()))?.len();
    ensure!(n <= MAXIMO, "es demasiado grande para editarlo aquí");
    Ok(std::fs::read(ruta)?)
}

fn texto(b: Vec<u8>) -> Result<String> {
    String::from_utf8(b).map_err(|_| anyhow!("no está en UTF-8: no se puede editar aquí sin estropearlo"))
}

/// Como lo edita la interfaz: sin BOM y con `\n`.
fn para_editar(b: Vec<u8>) -> Result<String> {
    Ok(texto(b)?.trim_start_matches(BOM).replace("\r\n", "\n"))
}

fn copias(dir: &Path) -> Vec<String> {
    let mut v: Vec<String> = std::fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
    v.sort_by(|a, b| b.cmp(a));
    v
}

/// `dir`: donde se guardan sus copias.
pub fn leer(ruta: &Path, dir: &Path) -> Result<Archivo> {
    let b = bytes(ruta)?;
    let m = marca(&b);
    Ok(Archivo { texto: para_editar(b)?, marca: m, formato: formato(ruta), copias: copias(dir) })
}

/// El texto de una copia (`nombre`: uno de los que da `leer`).
pub fn leer_copia(dir: &Path, nombre: &str) -> Result<String> {
    ensure!(copias(dir).iter().any(|c| c == nombre), "no existe esa copia");
    para_editar(bytes(&dir.join(nombre))?)
}

/// Guarda con los finales de línea, el BOM y los atributos que tenía. `ahora`: la fecha, para el nombre de la copia.
pub fn guardar(ruta: &Path, dir: &Path, nuevo: &str, marca_vista: &str, ahora: &str) -> Result<()> {
    let antes = bytes(ruta)?;
    if marca(&antes) != marca_vista {
        bail!("el archivo ha cambiado desde que lo abriste: vuelve a cargarlo para no pisar esos cambios");
    }
    let nuevo = nuevo.replace("\r\n", "\n");
    comprobar(&formato(ruta), &nuevo)?;
    let viejo = texto(antes.clone())?;
    let mut sale = if viejo.contains("\r\n") { nuevo.replace('\n', "\r\n") } else { nuevo };
    if viejo.starts_with(BOM) {
        sale.insert_str(0, BOM);
    }
    if sale == viejo {
        return Ok(());
    }
    std::fs::create_dir_all(dir)?;
    let mut copia = dir.join(ahora);
    let mut i = 1;
    while copia.exists() {
        i += 1;
        copia = dir.join(format!("{ahora} ({i})"));
    }
    std::fs::write(&copia, &antes).context("no se pudo guardar la copia: no se ha cambiado nada")?;
    for c in copias(dir).into_iter().skip(COPIAS) {
        let _ = std::fs::remove_file(dir.join(c));
    }
    // Un archivo oculto o de solo lectura no se deja escribir: se le quitan los atributos y se le vuelven a poner.
    let a = atributos(ruta).unwrap_or(0);
    poner_atributos(ruta, 0)?;
    let res = std::fs::write(ruta, sale);
    if res.is_err() {
        let _ = std::fs::write(ruta, &antes);
    }
    poner_atributos(ruta, a)?;
    res.with_context(|| format!("no se pudo escribir {}", ruta.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn guarda_con_copia_y_no_pisa_lo_de_otros() {
        let t = tempfile::tempdir().unwrap();
        let (f, d) = (t.path().join("c.yaml"), t.path().join("copias"));
        std::fs::write(&f, "\u{feff}a: 1\r\nb: 2\r\n").unwrap();
        poner_atributos(&f, crate::atributos::OCULTO_SISTEMA).unwrap();
        let x = leer(&f, &d).unwrap();
        assert_eq!((x.texto.as_str(), x.formato.as_str()), ("a: 1\nb: 2\n", "yaml"));
        assert!(guardar(&f, &d, "a: [1\n", &x.marca, "t").is_err());
        assert!(copias(&d).is_empty());
        guardar(&f, &d, "a: 3\nb: 2\n", &x.marca, "t").unwrap();
        assert_eq!(std::fs::read_to_string(&f).unwrap(), "\u{feff}a: 3\r\nb: 2\r\n");
        assert_eq!(atributos(&f).unwrap() & 6, 6);
        assert!(guardar(&f, &d, "a: 4\n", &x.marca, "t").unwrap_err().to_string().contains("ha cambiado"));
        assert_eq!(leer_copia(&d, "t").unwrap(), "a: 1\nb: 2\n");
        assert!(leer_copia(&d, "..\\c.yaml").is_err());
        assert_eq!(formato(Path::new("x\\.env")), "env");
    }
}
