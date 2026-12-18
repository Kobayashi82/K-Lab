//! Los entornos de Python de un programa, leídos del disco (sin arrancar Python): su versión, CUDA y los paquetes.

use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::manifiesto::Programa;
use crate::rutas::{Raiz, con_comodin};

/// Los que se enseñan primero, en este orden.
const CLAVE: &[&str] = &["torch", "torchvision", "torchaudio", "transformers", "diffusers", "vllm", "onnxruntime", "onnxruntime-gpu", "gradio", "numpy"];

#[derive(Debug, Clone, Serialize)]
pub struct Paquete {
    /// Normalizado como en PyPI: minúsculas y guiones.
    pub nombre: String,
    pub version: String,
    pub clave: bool,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct Entorno {
    /// Relativa a la carpeta del programa.
    pub ruta: String,
    pub python: Option<String>,
    /// La de PyTorch; `None` si no hay torch o es el de CPU.
    pub cuda: Option<String>,
    pub paquetes: Vec<Paquete>,
    pub avisos: Vec<String>,
}

/// Un nombre de paquete como lo compara PyPI: `Open_WebUI` → `open-webui`.
pub fn normal(n: &str) -> String {
    let mut s = String::new();
    for c in n.chars() {
        let c = if matches!(c, '_' | '.' | '-') { '-' } else { c.to_ascii_lowercase() };
        if c != '-' || !s.ends_with('-') {
            s.push(c);
        }
    }
    s
}

fn clave_cfg(texto: &str, clave: &str) -> Option<String> {
    texto.lines().filter_map(|l| l.split_once('=')).find(|(k, _)| k.trim() == clave).map(|(_, v)| v.trim().to_string())
}

/// Un venv tiene `pyvenv.cfg`; un Python portable (ComfyUI), no: su versión sale de `python312._pth`.
fn leer(dir: &Path, base: &Path) -> Entorno {
    let mut e = Entorno { ruta: dir.strip_prefix(base).unwrap_or(dir).display().to_string(), ..Default::default() };
    match std::fs::read_to_string(dir.join("pyvenv.cfg")) {
        Ok(t) => {
            e.python = clave_cfg(&t, "version_info").or_else(|| clave_cfg(&t, "version"));
            if let Some(h) = clave_cfg(&t, "home").filter(|h| !Path::new(h).is_dir()) {
                e.avisos.push(format!("no existe el Python en el que se apoya: {h}"));
            }
        }
        Err(_) => {
            e.python = std::fs::read_dir(dir).into_iter().flatten().flatten().find_map(|f| {
                let n = f.file_name().to_string_lossy().into_owned();
                Some(format!("3.{}", n.strip_prefix("python3")?.strip_suffix("._pth")?))
            });
        }
    }
    let sitio = dir.join("Lib").join("site-packages");
    for f in std::fs::read_dir(&sitio).into_iter().flatten().flatten() {
        let n = f.file_name().to_string_lossy().into_owned();
        // `nombre-versión.dist-info`: el nombre nunca lleva guiones.
        if let Some((nombre, version)) = n.strip_suffix(".dist-info").and_then(|x| x.split_once('-')) {
            let nombre = normal(nombre);
            e.paquetes.push(Paquete { clave: CLAVE.contains(&nombre.as_str()), version: version.into(), nombre });
        }
    }
    let orden = |p: &Paquete| CLAVE.iter().position(|c| *c == p.nombre).unwrap_or(CLAVE.len());
    e.paquetes.sort_by(|a, b| orden(a).cmp(&orden(b)).then_with(|| a.nombre.cmp(&b.nombre)));
    // Dos carpetas del mismo paquete: una actualización que se quedó a medias.
    for w in e.paquetes.windows(2).filter(|w| w[0].nombre == w[1].nombre) {
        e.avisos.push(format!("{} está dos veces: {} y {}", w[0].nombre, w[0].version, w[1].version));
    }
    e.cuda = std::fs::read_to_string(sitio.join("torch").join("version.py")).ok().and_then(|t| {
        let v = t.lines().find(|l| l.starts_with("cuda"))?.split_once('=')?.1.trim().trim_matches(['\'', '"']).to_string();
        (v != "None").then_some(v)
    });
    if e.paquetes.is_empty() {
        e.avisos.push("no tiene paquetes instalados".into());
    }
    e
}

pub fn carpetas(p: &Programa, r: &Raiz) -> Vec<PathBuf> {
    let base = p.carpeta(r);
    p.python.iter().flat_map(|x| con_comodin(&base.join(r.expandir(x)))).collect()
}

/// Los entornos del programa, con los paquetes que no encajan entre sí en sus avisos.
pub fn entornos(p: &Programa, r: &Raiz) -> Vec<Entorno> {
    carpetas(p, r)
        .iter()
        .map(|d| {
            let mut e = leer(d, &p.carpeta(r));
            e.avisos.extend(conflictos(d));
            e
        })
        .collect()
}

/// Lo que dice `uv pip check` (no baja nada). Sin uv, no se dice nada.
fn conflictos(dir: &Path) -> Vec<String> {
    let args = ["pip", "check", "--offline", "--color", "never", "--python", &dir.to_string_lossy()];
    match crate::version::salida(Path::new("uv"), &args, dir) {
        Ok((false, s)) => s.lines().filter(|l| l.starts_with("The package")).map(|l| l.replace('`', "")).collect(),
        _ => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lee_un_venv() {
        let t = tempfile::tempdir().unwrap();
        let v = t.path().join("x").join(".venv");
        let sp = v.join("Lib").join("site-packages");
        for d in ["torch-2.7.1+cu128.dist-info", "Open_WebUI-0.14.2.dist-info", "torch", "a-1.dist-info", "a-2.dist-info"] {
            std::fs::create_dir_all(sp.join(d)).unwrap();
        }
        std::fs::write(sp.join("torch").join("version.py"), "from typing import Optional\ncuda: Optional[str] = '12.8'\n").unwrap();
        std::fs::write(v.join("pyvenv.cfg"), "home = Z:\\no\nversion_info = 3.12.11\n").unwrap();
        assert_eq!(con_comodin(&t.path().join("*").join(".venv")), [v.clone()]);
        let e = leer(&v, t.path());
        assert_eq!((e.python.as_deref(), e.cuda.as_deref()), (Some("3.12.11"), Some("12.8")));
        assert_eq!((e.paquetes[0].nombre.as_str(), e.paquetes[0].version.as_str(), e.paquetes[0].clave), ("torch", "2.7.1+cu128", true));
        assert!(e.paquetes.iter().any(|p| p.nombre == "open-webui"));
        assert_eq!(e.avisos.len(), 2, "{:?}", e.avisos);
    }
}
