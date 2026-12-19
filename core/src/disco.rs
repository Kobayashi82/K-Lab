//! Lo que ocupa un programa en el disco, por partes. No sigue junctions ni enlaces: los modelos, que cuelgan de ellos,
//! se cuentan aparte (modelos.rs).

use std::os::windows::fs::MetadataExt;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::manifiesto::Programa;
use crate::rutas::Raiz;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Parte {
    pub nombre: String,
    pub bytes: u64,
    pub archivos: u64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Medida {
    /// Cuándo se midió (segundos Unix).
    pub cuando: f64,
    /// De mayor a menor.
    pub partes: Vec<Parte>,
}

const ES_ENLACE: u32 = 0x400; // FILE_ATTRIBUTE_REPARSE_POINT

/// Recorre `dir` y le pasa a `f` cada archivo con su tamaño, sin seguir enlaces.
pub fn recorrer(dir: &Path, f: &mut impl FnMut(&Path, u64)) {
    let mut pila = vec![dir.to_path_buf()];
    while let Some(d) = pila.pop() {
        for e in std::fs::read_dir(&d).into_iter().flatten().flatten() {
            // En Windows sale del propio listado: no abre cada archivo.
            let Ok(m) = e.metadata() else { continue };
            if m.file_attributes() & ES_ENLACE != 0 {
                continue;
            }
            if m.is_dir() {
                pila.push(e.path());
            } else {
                f(&e.path(), m.len());
            }
        }
    }
}

/// Lo que queda libre en el disco de una carpeta.
pub fn libre(dir: &Path) -> std::io::Result<u64> {
    use std::os::windows::ffi::OsStrExt;
    let ruta: Vec<u16> = dir.as_os_str().encode_wide().chain([0]).collect();
    let mut n = 0u64;
    // SAFETY: `ruta` acaba en cero y `n` vive hasta que vuelve; los otros dos resultados no se piden.
    let bien = unsafe { windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW(ruta.as_ptr(), &mut n, std::ptr::null_mut(), std::ptr::null_mut()) };
    if bien == 0 { Err(std::io::Error::last_os_error()) } else { Ok(n) }
}

/// Reparte lo que hay en la carpeta del programa; cada archivo va a la parte más concreta que lo contiene. Los modelos
/// que guarda dentro (Echo) no se cuentan aquí.
pub fn medir(p: &Programa, r: &Raiz) -> Vec<Parte> {
    let base = p.carpeta(r);
    let mut zonas: Vec<(PathBuf, Option<String>)> = crate::dependencias::carpetas(p, r).into_iter().map(|d| (d, Some("Entorno de Python".into()))).collect();
    zonas.extend(p.disco.iter().map(|c| (p.carpeta_extra(r, c), Some(c.nombre.clone()))));
    zonas.extend(crate::modelos::rutas_de(p, r).into_iter().filter(|d| d.starts_with(&base)).map(|d| (d, None)));
    zonas.sort_by_key(|(d, _)| std::cmp::Reverse(d.components().count()));
    // Lo que se guarda fuera de su carpeta (el volcado de Strata, en Cache) se mide además de ella.
    let fuera: Vec<PathBuf> = zonas.iter().map(|z| z.0.clone()).filter(|z| !z.starts_with(&base)).collect();
    let mut partes: Vec<Parte> = Vec::new();
    for d in std::iter::once(&base).chain(&fuera) {
        recorrer(d, &mut |f, bytes| {
            let nombre = match zonas.iter().find(|(z, _)| f.starts_with(z)) {
                Some((_, None)) => return,
                Some((_, Some(n))) => n.as_str(),
                None if f.components().any(|c| c.as_os_str() == ".git") => "Historial de git",
                None => "Programa",
            };
            match partes.iter_mut().find(|x| x.nombre == nombre) {
                Some(x) => {
                    x.bytes += bytes;
                    x.archivos += 1;
                }
                None => partes.push(Parte { nombre: nombre.into(), bytes, archivos: 1 }),
            }
        });
    }
    partes.sort_by_key(|x| std::cmp::Reverse(x.bytes));
    partes
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reparte_por_zonas_y_no_sigue_junctions() {
        let t = tempfile::tempdir().unwrap();
        let r = Raiz::de_repo(t.path().join("K-Lab")).unwrap();
        let b = t.path().join("P");
        let archivos = [(b.join("a.exe"), 10), (b.join(".venv\\x.dll"), 100), (b.join("Salida\\c.mp3"), 50), (b.join(".git\\o"), 5), (b.join("pesos\\m.onnx"), 999), (t.path().join("Modelos\\m.gguf"), 9999), (t.path().join("Cache\\P\\k"), 7)];
        for (f, n) in archivos {
            std::fs::create_dir_all(f.parent().unwrap()).unwrap();
            std::fs::write(f, vec![0u8; n]).unwrap();
        }
        junction::create(t.path().join("Modelos"), b.join("models")).unwrap();
        let p: Programa = toml::from_str(
            r"nombre='P'
categoria='Texto'
carpeta='{raiz}\P'
python=['.venv']
modelos=['pesos']
disco=[{nombre='Salida',ruta='Salida'},{nombre='Volcado',ruta='{raiz}\Cache\P'}]",
        )
        .unwrap();
        let v: Vec<_> = medir(&p, &r).into_iter().map(|x| (x.nombre, x.bytes)).collect();
        let e = |n: &str, b| (n.to_string(), b);
        assert_eq!(v, [e("Entorno de Python", 100), e("Salida", 50), e("Programa", 10), e("Volcado", 7), e("Historial de git", 5)]);
    }
}
