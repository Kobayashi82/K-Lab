//! Leer un registro que va creciendo (el de un programa o la consola que guarda K-Lab) a trozos: la primera vez el
//! final, y después lo nuevo desde donde se quedó.

use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

use anyhow::{Context, Result};
use serde::Serialize;

/// Lo que se devuelve la primera vez (y cuando el archivo vuelve a empezar): el final, no todo.
pub const COLA: u64 = 192 * 1024;
/// Lo más que se devuelve de una vez, para no atascar la interfaz si el programa escribe mucho de golpe.
const MAXIMO: u64 = 1024 * 1024;

#[derive(Debug, Clone, Serialize)]
pub struct Trozo {
    pub texto: String,
    /// Dónde acaba lo leído: el `desde` de la próxima vez.
    pub fin: u64,
    /// Lo que mide el archivo.
    pub tamano: u64,
    /// El texto no sigue a lo que ya se tenía (primera vez, el archivo se ha vaciado o se ha saltado parte): hay que
    /// empezar de nuevo con él.
    pub nuevo: bool,
    /// Lo de antes de este texto que no se ha enviado.
    pub omitido: u64,
    /// Segundos Unix de la última escritura.
    pub modificado: Option<f64>,
}

/// Lo que hay desde `desde`; sin él (o si el archivo ha encogido), los últimos `COLA` bytes empezando en una línea.
/// Nunca corta un carácter UTF-8 por la mitad: lo que quede a medias se lee la próxima vez.
pub fn leer(ruta: &Path, desde: Option<u64>) -> Result<Trozo> {
    let mut f = std::fs::File::open(ruta).with_context(|| format!("no se puede abrir {}", ruta.display()))?;
    let meta = f.metadata()?;
    let tamano = meta.len();
    let modificado = meta.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_secs_f64());
    let (mut inicio, mut nuevo) = match desde {
        Some(d) if d <= tamano => (d, false),
        _ => (tamano.saturating_sub(COLA), true),
    };
    if tamano - inicio > MAXIMO {
        inicio = tamano - MAXIMO;
        nuevo = true;
    }
    f.seek(SeekFrom::Start(inicio))?;
    let mut bytes = Vec::with_capacity((tamano - inicio) as usize);
    f.take(tamano - inicio).read_to_end(&mut bytes)?;
    let mut salto = 0;
    if nuevo && inicio > 0 {
        // Empezar en una línea entera.
        salto = bytes.iter().position(|b| *b == b'\n').map_or(0, |i| i + 1);
    }
    let cuerpo = &bytes[salto..];
    // Lo que acaba a medias de un carácter se deja para la próxima vez.
    let util = match std::str::from_utf8(cuerpo) {
        Ok(_) => cuerpo.len(),
        Err(e) if e.error_len().is_none() => e.valid_up_to(),
        Err(_) => cuerpo.len(),
    };
    Ok(Trozo {
        texto: String::from_utf8_lossy(&cuerpo[..util]).into_owned(),
        fin: inicio + (salto + util) as u64,
        tamano,
        nuevo,
        omitido: if nuevo { inicio + salto as u64 } else { 0 },
        modificado,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn sigue_un_archivo_que_crece() {
        let t = tempfile::tempdir().unwrap();
        let ruta = t.path().join("a.log");
        std::fs::write(&ruta, "uno\ndos\n").unwrap();
        let a = leer(&ruta, None).unwrap();
        assert!(a.nuevo);
        assert_eq!(a.texto, "uno\ndos\n");
        let mut f = std::fs::OpenOptions::new().append(true).open(&ruta).unwrap();
        // «ñ» son dos bytes: se escribe solo el primero y no debe salir aún.
        f.write_all(b"tres \xc3").unwrap();
        let b = leer(&ruta, Some(a.fin)).unwrap();
        assert!(!b.nuevo);
        assert_eq!(b.texto, "tres ");
        f.write_all(b"\xb1\n").unwrap();
        let c = leer(&ruta, Some(b.fin)).unwrap();
        assert_eq!(c.texto, "ñ\n");
        // Si el archivo vuelve a empezar (el programa se ha arrancado otra vez), se nota.
        std::fs::write(&ruta, "x\n").unwrap();
        let d = leer(&ruta, Some(c.fin)).unwrap();
        assert!(d.nuevo);
        assert_eq!(d.texto, "x\n");
    }

    #[test]
    fn la_primera_vez_solo_el_final_y_desde_una_linea() {
        let t = tempfile::tempdir().unwrap();
        let ruta = t.path().join("b.log");
        let linea = "0123456789abcdefghijklmnopqrstuvwxyz\n";
        std::fs::write(&ruta, linea.repeat((COLA as usize / linea.len()) * 2)).unwrap();
        let a = leer(&ruta, None).unwrap();
        assert!(a.texto.len() as u64 <= COLA);
        assert!(a.texto.starts_with('0'));
        assert_eq!(a.omitido + a.texto.len() as u64, a.tamano);
        assert_eq!(a.fin, a.tamano);
    }
}
