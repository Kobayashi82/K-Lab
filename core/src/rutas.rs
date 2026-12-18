//! Dónde está K-Lab y cómo se escriben las rutas en los manifiestos y en `entorno.json`.
//!
//! `{raiz}` es la carpeta de todo (E:\K-Lab), la que contiene el repo; `%VARIABLE%` se cambia por su valor. Así los
//! archivos no dependen de la letra del disco ni de la carpeta del usuario.

use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
pub struct Raiz {
    /// La carpeta de todo: la que tiene Texto, Audio, Modelos...
    pub raiz: PathBuf,
    /// El repo: la que tiene `entorno.json` y `programas`.
    pub repo: PathBuf,
}

impl Raiz {
    /// Busca el repo subiendo desde `desde` (la carpeta del exe): el primero que tenga `entorno.json` y `programas`.
    /// `KLAB_REPO` lo fija a mano (para pruebas).
    pub fn buscar(desde: &Path) -> Option<Raiz> {
        if let Some(r) = std::env::var_os("KLAB_REPO") {
            return Raiz::de_repo(PathBuf::from(r));
        }
        desde.ancestors().find(|d| d.join("entorno.json").is_file() && d.join("programas").is_dir()).and_then(|d| Raiz::de_repo(d.to_path_buf()))
    }

    pub fn de_repo(repo: PathBuf) -> Option<Raiz> {
        let raiz = repo.parent()?.to_path_buf();
        Some(Raiz { raiz, repo })
    }

    /// Cambia `{raiz}` y las `%VARIABLES%` de un texto de ruta.
    pub fn expandir(&self, s: &str) -> String {
        expandir_variables(&s.replace("{raiz}", &self.raiz.to_string_lossy()))
    }

    pub fn ruta(&self, s: &str) -> PathBuf {
        PathBuf::from(self.expandir(s))
    }
}

/// Las carpetas que hay para una ruta en la que algún tramo es `*` (cualquier carpeta). Sin `*`, ella misma si existe.
pub fn con_comodin(ruta: &Path) -> Vec<PathBuf> {
    let mut v = vec![PathBuf::new()];
    for c in ruta.components() {
        if c.as_os_str() == "*" {
            v = v.iter().flat_map(|b| std::fs::read_dir(b).into_iter().flatten().flatten().map(|e| e.path())).filter(|p| p.is_dir()).collect();
        } else {
            v.iter_mut().for_each(|b| b.push(c));
        }
    }
    v.retain(|p| p.is_dir());
    v.sort();
    v
}

/// `%NOMBRE%` por el valor de la variable; si no existe, se deja como está.
pub fn expandir_variables(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut resto = s;
    while let Some(i) = resto.find('%') {
        out.push_str(&resto[..i]);
        let tras = &resto[i + 1..];
        match tras.find('%') {
            Some(j) if j > 0 && !tras[..j].contains(['\\', '/', ' ']) => {
                let nombre = &tras[..j];
                match std::env::var(nombre) {
                    Ok(v) => out.push_str(&v),
                    Err(_) => out.push_str(&resto[i..i + j + 2]),
                }
                resto = &tras[j + 1..];
            }
            _ => {
                out.push('%');
                resto = tras;
            }
        }
    }
    out.push_str(resto);
    out
}

/// Comparación de rutas de Windows: sin distinguir mayúsculas ni la barra del final.
pub fn misma_ruta(a: &Path, b: &Path) -> bool {
    let n = |p: &Path| p.to_string_lossy().trim_end_matches(['\\', '/']).replace('/', "\\").to_lowercase();
    n(a) == n(b)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn expande_raiz_y_variables() {
        let r = Raiz { raiz: PathBuf::from(r"E:\K-Lab"), repo: PathBuf::from(r"E:\K-Lab\K-Lab") };
        // SAFETY: los tests de este módulo no leen esta variable a la vez desde otro hilo.
        unsafe { std::env::set_var("KLAB_PRUEBA", r"C:\x") };
        assert_eq!(r.expandir(r"{raiz}\Texto\%KLAB_PRUEBA%"), r"E:\K-Lab\Texto\C:\x");
        assert_eq!(r.expandir("50% y %NO_EXISTE_ESTA%"), "50% y %NO_EXISTE_ESTA%");
        assert_eq!(r.expandir("100%"), "100%");
    }

    #[test]
    fn compara_rutas_como_windows() {
        assert!(misma_ruta(Path::new(r"E:\K-Lab\Texto\"), Path::new(r"e:\k-lab\texto")));
        assert!(!misma_ruta(Path::new(r"E:\K-Lab\Texto"), Path::new(r"E:\K-Lab\Text")));
    }
}
