//! Los JSON en los que K-Lab guarda lo suyo. Se escriben aparte y enteros antes de cambiarlos por el de antes: un corte de
//! luz a mitad no los estropea. Si aun así uno no se entiende, no se pisa: se aparta (`<nombre>.<fecha>.roto`) y se sigue
//! con la última copia buena de las que se hacen cada día en `datos\respaldo`.

use std::fs::File;
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

use anyhow::{Context, Result};
use serde::{Serialize, de::DeserializeOwned};

use crate::{apunta, avisos, diario::hora};

/// Las copias de cada día, al lado de los archivos: `respaldo\2026-12-24\<nombre>`.
const RESPALDO: &str = "respaldo";
/// La de hoy, hasta que está entera.
const A_MEDIAS: &str = ".a-medias";
/// Los días que se guardan.
const DIAS: usize = 10;

pub fn escribir(ruta: &Path, v: &impl Serialize) -> Result<()> {
    escribir_bytes(ruta, &serde_json::to_vec_pretty(v)?)
}

pub fn escribir_bytes(ruta: &Path, b: &[u8]) -> Result<()> {
    // Cada uno con su nombre: dos a la vez no se estorban.
    static N: AtomicU32 = AtomicU32::new(0);
    let tmp = ruta.with_extension(format!("{}.tmp", N.fetch_add(1, Ordering::Relaxed)));
    let escribir = || -> std::io::Result<()> {
        if let Some(d) = ruta.parent() {
            std::fs::create_dir_all(d)?;
        }
        let mut f = File::create(&tmp)?;
        f.write_all(b)?;
        // Que esté en el disco antes de quitar el de antes.
        f.sync_all()?;
        drop(f);
        insistir(|| std::fs::rename(&tmp, ruta))
    };
    let r = escribir();
    if r.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    r.with_context(|| format!("no se pudo guardar {}", ruta.display()))
}

/// El antivirus o una copia de seguridad pueden tener cogido el archivo un momento.
fn insistir<T>(f: impl Fn() -> std::io::Result<T>) -> std::io::Result<T> {
    for _ in 0..10 {
        match f() {
            Err(e) if e.kind() != ErrorKind::NotFound => std::thread::sleep(Duration::from_millis(30)),
            r => return r,
        }
    }
    f()
}

fn entender<T: DeserializeOwned>(b: &[u8]) -> serde_json::Result<T> {
    serde_json::from_slice(b.strip_prefix(b"\xef\xbb\xbf").unwrap_or(b))
}

/// Lo guardado; si no hay nada, lo de partida. Falla si está y no se puede leer: quien vaya a cambiarlo no debe seguir, que
/// lo perdería.
pub fn leer_o_falla<T: DeserializeOwned + Default>(ruta: &Path) -> Result<T> {
    let b = match insistir(|| std::fs::read(ruta)) {
        Ok(b) => b,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(T::default()),
        Err(e) => return Err(e).with_context(|| format!("no se puede leer {}", ruta.display())),
    };
    let e = match entender(&b) {
        Ok(v) => return Ok(v),
        Err(e) => e,
    };
    let roto = ruta.with_extension(format!("{}.roto", hora().replace(':', "").replace(' ', "_")));
    insistir(|| std::fs::rename(ruta, &roto)).with_context(|| format!("{} no se entiende ({e}) y no se puede apartar", ruta.display()))?;
    let (nombre, roto) = (ruta.file_name().unwrap_or_default().display().to_string(), roto.file_name().unwrap_or_default().display().to_string());
    let avisar = |queda: &str| avisos::poner(&format!("datos: {nombre}"), Some(format!("El archivo {nombre} de K-Lab estaba dañado ({e}) y se ha apartado como {roto}. {queda}")));
    // En `datos` o en una carpeta suya.
    for base in ruta.ancestors().skip(1).take(2) {
        let Ok(suya) = ruta.strip_prefix(base) else { continue };
        for d in dias(&base.join(RESPALDO)).into_iter().rev() {
            if let Some((b, v)) = std::fs::read(d.join(suya)).ok().and_then(|b| entender(&b).ok().map(|v| (b, v))) {
                escribir_bytes(ruta, &b)?;
                avisar(&format!("Se ha recuperado la copia del {}.", d.file_name().unwrap_or_default().display()));
                return Ok(v);
            }
        }
    }
    avisar("No había ninguna copia: se empieza de cero.");
    Ok(T::default())
}

/// Lo mismo, para lo que se puede rehacer: si no se puede leer, lo de partida.
pub fn leer<T: DeserializeOwned + Default>(ruta: &Path) -> T {
    leer_o_falla(ruta).inspect_err(|e| apunta!("{e:#}")).unwrap_or_default()
}

/// Las copias que hay, de la más vieja a la más nueva.
fn dias(respaldo: &Path) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(respaldo).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.is_dir() && !p.ends_with(A_MEDIAS)).collect();
    v.sort();
    v
}

/// El día de la última copia.
pub fn ultimo_respaldo(datos: &Path) -> Option<String> {
    Some(dias(&datos.join(RESPALDO)).last()?.file_name()?.to_string_lossy().into_owned())
}

fn es_json(p: &Path) -> bool {
    p.extension().is_some_and(|e| e == "json") && p.is_file()
}

/// Copia los JSON de `datos` y los de las `otras` carpetas (cada una, con el nombre que se le da) en la copia de hoy, si
/// aún no está hecha. Los que no se entienden no se copian: la de ayer vale más. Devuelve si la ha hecho.
pub fn respaldar(datos: &Path, otras: &[(String, PathBuf)], hoy: &str) -> Result<bool> {
    let dir = datos.join(RESPALDO);
    let destino = dir.join(hoy);
    if destino.is_dir() {
        return Ok(false);
    }
    let a_medias = dir.join(A_MEDIAS);
    if a_medias.exists() {
        std::fs::remove_dir_all(&a_medias)?;
    }
    for (nombre, de) in std::iter::once(("", datos)).chain(otras.iter().map(|(n, d)| (n.as_str(), d.as_path()))) {
        for f in std::fs::read_dir(de).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| es_json(p)) {
            let b = std::fs::read(&f).with_context(|| format!("no se puede leer {}", f.display()))?;
            if entender::<serde::de::IgnoredAny>(&b).is_err() {
                apunta!("{} no se entiende: no se copia", f.display());
                continue;
            }
            let a = a_medias.join(nombre).join(f.file_name().unwrap_or_default());
            std::fs::create_dir_all(a.parent().unwrap_or(&a_medias))?;
            std::fs::write(a, b)?;
        }
    }
    if !a_medias.is_dir() {
        return Ok(false);
    }
    std::fs::rename(&a_medias, &destino)?;
    let l = dias(&dir);
    for d in &l[..l.len().saturating_sub(DIAS)] {
        std::fs::remove_dir_all(d)?;
    }
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lo_roto_no_se_pisa_y_vale_la_ultima_copia_buena() {
        let t = tempfile::tempdir().unwrap();
        let f = t.path().join("a.json");
        assert_eq!(leer::<Vec<u32>>(&f), Vec::<u32>::new());
        escribir(&f, &[1, 2]).unwrap();
        assert_eq!(leer::<Vec<u32>>(&f), [1, 2]);
        assert!(respaldar(t.path(), &[], "2026-01-01").unwrap() && !respaldar(t.path(), &[], "2026-01-01").unwrap());
        // Un corte de luz: el archivo, lleno de ceros.
        std::fs::write(&f, [0; 9]).unwrap();
        // La copia de ese día no lo lleva.
        std::fs::write(t.path().join("b.json"), "{}").unwrap();
        assert!(respaldar(t.path(), &[], "2026-01-02").unwrap());
        assert_eq!(leer::<Vec<u32>>(&f), [1, 2]);
        assert_eq!(leer_o_falla::<Vec<u32>>(&f).unwrap(), [1, 2]);
        // Lo roto se queda, una vez, y nada a medias.
        let con = |x: &str| std::fs::read_dir(t.path()).unwrap().flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e == x)).collect::<Vec<_>>();
        assert!(con("tmp").is_empty() && con("roto").len() == 1 && std::fs::read(&con("roto")[0]).unwrap() == [0; 9]);
        // En una carpeta de dentro, y sin copia: lo de partida.
        let g = t.path().join("grafica").join("g.json");
        escribir(&g, &3).unwrap();
        respaldar(t.path(), &[("grafica".into(), t.path().join("grafica"))], "2026-01-03").unwrap();
        std::fs::write(&g, "{").unwrap();
        assert_eq!(leer::<u32>(&g), 3);
        std::fs::write(t.path().join("n.json"), "{").unwrap();
        assert_eq!(leer::<u32>(&t.path().join("n.json")), 0);
    }

    #[test]
    fn se_guardan_los_ultimos_dias() {
        let t = tempfile::tempdir().unwrap();
        let otra = t.path().join("Pruebas");
        escribir(&t.path().join("a.json"), &1).unwrap();
        escribir(&otra.join("p.json"), &2).unwrap();
        for d in 1..=DIAS + 2 {
            respaldar(t.path(), &[("pruebas".into(), otra.clone())], &format!("2026-01-{d:02}")).unwrap();
        }
        let l = dias(&t.path().join(RESPALDO));
        assert!(l.len() == DIAS && l[0].ends_with("2026-01-03") && l[0].join("pruebas").join("p.json").is_file());
    }
}
