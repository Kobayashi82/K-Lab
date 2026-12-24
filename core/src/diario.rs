//! El registro del propio K-Lab: lo que falla por dentro queda en `datos\consolas\k-lab.log`, con su hora, y se ve en
//! Ajustes. K-Lab no tiene consola: sin él, los avisos y los errores internos no los vería nadie.

use std::fmt::Arguments;
use std::fs::File;
use std::io::Write;
use std::path::{Path, PathBuf};

use parking_lot::Mutex;

/// Cuando pasa de esto, se empieza otro y el que había queda como `<nombre>.anterior.log`.
const MAXIMO: u64 = 1024 * 1024;

struct Abierto {
    ruta: PathBuf,
    archivo: File,
    bytes: u64,
}

static DIARIO: Mutex<Option<Abierto>> = Mutex::new(None);

/// Lo mismo que `eprintln!`, y además en el registro.
#[macro_export]
macro_rules! apunta {
    ($($t:tt)*) => { $crate::diario::apuntar(format_args!($($t)*)) };
}

fn abierto(ruta: &Path) -> std::io::Result<Abierto> {
    if let Some(d) = ruta.parent() {
        std::fs::create_dir_all(d)?;
    }
    if std::fs::metadata(ruta).is_ok_and(|m| m.len() > MAXIMO) {
        std::fs::rename(ruta, ruta.with_extension("anterior.log"))?;
    }
    let archivo = File::options().create(true).append(true).open(ruta)?;
    Ok(Abierto { ruta: ruta.into(), bytes: archivo.metadata()?.len(), archivo })
}

/// Desde aquí se apunta en ese archivo. Antes (y en las pruebas), solo sale por la consola.
pub fn abrir(ruta: &Path) {
    match abierto(ruta) {
        Ok(a) => *DIARIO.lock() = Some(a),
        Err(e) => eprintln!("no se puede abrir {}: {e}", ruta.display()),
    }
}

pub fn apuntar(t: Arguments) {
    let t = t.to_string();
    eprintln!("{t}");
    let mut d = DIARIO.lock();
    let Some(a) = d.as_mut() else { return };
    if a.bytes > MAXIMO
        && let Ok(otro) = abierto(&a.ruta.clone())
    {
        *a = otro;
    }
    // Lo que ocupa varias líneas, metido hacia dentro: cada apunte empieza por su hora.
    let l = format!("{} {}\n", hora(), t.trim_end().replace('\n', "\n    "));
    if a.archivo.write_all(l.as_bytes()).is_ok() {
        a.bytes += l.len() as u64;
    }
}

/// `2026-12-24 10:31:05`, la hora de aquí.
pub fn hora() -> String {
    // SAFETY: solo rellena la estructura, que es nuestra.
    let t = unsafe {
        let mut t = std::mem::zeroed();
        windows_sys::Win32::System::SystemInformation::GetLocalTime(&mut t);
        t
    };
    format!("{}-{:02}-{:02} {:02}:{:02}:{:02}", t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn apunta_y_empieza_otro_cuando_crece() {
        let t = tempfile::tempdir().unwrap();
        let f = t.path().join("consolas").join("k-lab.log");
        abrir(&f);
        crate::apunta!("no va: {}\ny otra línea", 3);
        let dicho = std::fs::read_to_string(&f).unwrap();
        assert!(dicho.contains(" no va: 3\n    y otra línea\n") && dicho.starts_with("20"), "{dicho}");
        DIARIO.lock().as_mut().unwrap().bytes = MAXIMO + 1;
        std::fs::write(&f, vec![b'x'; MAXIMO as usize + 1]).unwrap();
        crate::apunta!("nuevo");
        assert!(std::fs::metadata(&f).unwrap().len() < 100 && f.with_extension("anterior.log").is_file());
        *DIARIO.lock() = None;
    }
}
