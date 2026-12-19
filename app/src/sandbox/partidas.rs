//! De lo que parten las pruebas: las voces que se clonan, los audios y las imágenes. K-Lab guarda su copia de cada uno, con su
//! huella por nombre, en `Pruebas\Audios` y `Pruebas\Imagenes`; cómo se llaman para el usuario va al lado, en `nombres.json`. Así
//! se pueden usar en otra prueba, y las que el usuario guarda no se borran aunque no las use ninguna.

use std::collections::{BTreeMap, HashSet};
use std::io::Read;
use std::path::Path;
use std::time::UNIX_EPOCH;

use anyhow::{Context, Result, bail, ensure};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::{APARTE, Carpetas, escribir, jsons};

const NOMBRES: &str = "nombres.json";
const MAX_NOMBRE: usize = 80;

#[derive(Clone, Copy, PartialEq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Que {
    Voces,
    Imagenes,
}

#[derive(Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Ficha {
    nombre: String,
    /// No se borra aunque no la use ninguna prueba.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    guardada: bool,
}

type Fichas = BTreeMap<String, Ficha>;

/// Una prueba que usa un archivo, o un resultado de cuando lo usaba.
struct Uso {
    archivo: String,
    prueba: String,
    /// Lo que dice, si es la voz que hay que clonar.
    texto: String,
    ahora: bool,
}

/// Si falta, no hay ninguna; si no se entiende, es un fallo: sin saber cuáles están guardadas no se puede borrar nada.
fn leer(dir: &Path) -> Result<Fichas> {
    match std::fs::read(dir.join(NOMBRES)) {
        Ok(b) => serde_json::from_slice(&b).context("los nombres de las voces o las imágenes no se entienden"),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Fichas::new()),
        Err(e) => Err(e.into()),
    }
}

/// Si es la muestra de una voz, que va a 44,1 kHz; los audios para transcribir van a 16.
fn es_voz(f: &Path) -> bool {
    let mut b = [0; 28];
    std::fs::File::open(f).and_then(|mut f| f.read_exact(&mut b)).is_ok() && b[24..28] == 44_100u32.to_le_bytes()
}

impl Carpetas {
    fn de_que(&self, que: Que) -> &Path {
        if que == Que::Voces { &self.audios } else { &self.imagenes }
    }

    /// Le pone el nombre de su archivo original a uno recién añadido, si no tenía.
    pub fn nombrar(&self, que: Que, archivo: &str, nombre: &str) -> Result<()> {
        let (dir, nombre) = (self.de_que(que), nombre.trim().chars().take(MAX_NOMBRE).collect::<String>());
        let mut l = leer(dir)?;
        if nombre.is_empty() || l.get(archivo).is_some_and(|f| !f.nombre.is_empty()) {
            return Ok(());
        }
        l.entry(archivo.into()).or_default().nombre = nombre;
        escribir(&dir.join(NOMBRES), &l)
    }

    /// Lo que dice el usuario de uno: su nombre y si se guarda siempre.
    pub fn cambiar_partida(&self, que: Que, archivo: &str, nombre: &str, guardada: bool) -> Result<()> {
        if que == Que::Voces { self.audio(archivo)? } else { self.imagen(archivo)? };
        let nombre = nombre.trim();
        ensure!(nombre.chars().count() <= MAX_NOMBRE, "el nombre puede tener {MAX_NOMBRE} letras como mucho");
        let dir = self.de_que(que);
        let mut l = leer(dir)?;
        l.insert(archivo.into(), Ficha { nombre: nombre.into(), guardada });
        escribir(&dir.join(NOMBRES), &l)
    }

    /// Borra una, si no la usa nadie: una prueba o un resultado sin ella se quedaría cojo.
    pub fn borrar_partida(&self, que: Que, archivo: &str) -> Result<()> {
        let f = if que == Que::Voces { self.audio(archivo)? } else { self.imagen(archivo)? };
        if let Some(u) = self.usos()?.iter().filter(|u| u.archivo == archivo).max_by_key(|u| u.ahora) {
            bail!("{} «{}»", if u.ahora { "la usa la prueba" } else { "la usan los resultados de una versión anterior de" }, u.prueba);
        }
        std::fs::remove_file(f)?;
        let dir = self.de_que(que);
        let mut l = leer(dir)?;
        if l.remove(archivo).is_some() {
            escribir(&dir.join(NOMBRES), &l)?;
        }
        Ok(())
    }

    /// Las que hay, de la más nueva a la más vieja, con las pruebas que las usan.
    pub fn partidas(&self, que: Que) -> Result<Vec<Value>> {
        let dir = self.de_que(que);
        let (fichas, usos) = (leer(dir)?, self.usos()?);
        let mut v: Vec<(u64, Value)> = std::fs::read_dir(dir)
            .into_iter()
            .flatten()
            .flatten()
            .filter(|e| if que == Que::Voces { e.path().extension().is_some_and(|x| x == "wav") && es_voz(&e.path()) } else { e.path().extension().is_some_and(|x| x == "png") })
            .map(|e| {
                let archivo = e.file_name().to_string_lossy().into_owned();
                let f = fichas.get(&archivo).cloned().unwrap_or_default();
                let suyos: Vec<&Uso> = usos.iter().filter(|u| u.archivo == archivo).collect();
                let mut usan: Vec<&str> = suyos.iter().filter(|u| u.ahora).map(|u| u.prueba.as_str()).collect();
                usan.sort_unstable();
                usan.dedup();
                // Lo que dice ahora la prueba, antes que lo que decía la de un resultado.
                let texto = suyos.iter().filter(|u| !u.texto.is_empty()).max_by_key(|u| u.ahora).map(|u| u.texto.as_str());
                let cuando = e.metadata().and_then(|m| m.modified()).ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map_or(0, |d| d.as_secs());
                (cuando, json!({ "archivo": archivo, "nombre": f.nombre, "guardada": f.guardada, "texto": texto.unwrap_or_default(), "usan": usan, "era": suyos.first().map(|u| &u.prueba) }))
            })
            .collect();
        v.sort_by_key(|x| std::cmp::Reverse(x.0));
        Ok(v.into_iter().map(|x| x.1).collect())
    }

    /// Todos los archivos que usan las pruebas, como están y como eran en cada resultado.
    fn usos(&self) -> Result<Vec<Uso>> {
        let resultados = std::fs::read_dir(&self.resultados).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.is_dir());
        let mut v = Vec::new();
        for f in jsons(&self.pruebas).into_iter().chain(resultados.flat_map(|d| jsons(&d))).filter(|f| !APARTE.iter().any(|a| f.ends_with(format!("{a}.json")))) {
            let j: Value = serde_json::from_slice(&std::fs::read(&f)?)?;
            let ahora = j["textos"].is_array();
            let p = if ahora { &j } else { &j["prueba"] };
            let mut usa = |archivo: &Value, texto: &Value| {
                if let Some(a) = archivo.as_str() {
                    v.push(Uso { archivo: a.into(), prueba: p["nombre"].as_str().unwrap_or_default().into(), texto: texto.as_str().unwrap_or_default().into(), ahora });
                }
            };
            usa(&p["muestra"]["audio"], &p["muestra"]["texto"]);
            for t in p["textos"].as_array().context("sin textos")? {
                t["imagenes"].as_array().into_iter().flatten().chain([&t["audio"]]).for_each(|a| usa(a, &Value::Null));
            }
        }
        Ok(v)
    }

    /// Borra las imágenes y los audios que ya no usa ninguna prueba ni ningún resultado, menos los que el usuario ha guardado. Los
    /// de hoy se dejan: pueden ser de una prueba que se está escribiendo. Si algún archivo no se entiende, no se borra nada.
    pub fn limpiar_partidas(&self) -> Result<()> {
        let usadas: HashSet<String> = self.usos()?.into_iter().map(|u| u.archivo).collect();
        let dirs = [&self.imagenes, &self.audios].map(|d| leer(d).map(|l| (d, l)));
        for x in dirs.into_iter().collect::<Result<Vec<_>>>()? {
            let (dir, mut fichas) = x;
            for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
                let n = e.file_name().to_string_lossy().into_owned();
                let vieja = e.metadata().and_then(|m| m.modified()).ok().and_then(|m| m.elapsed().ok()).is_some_and(|t| t.as_secs() > 86_400);
                if vieja && n != NOMBRES && !usadas.contains(&n) && !fichas.get(&n).is_some_and(|f| f.guardada) {
                    std::fs::remove_file(e.path())?;
                }
            }
            let antes = fichas.len();
            fichas.retain(|n, _| dir.join(n).is_file());
            if fichas.len() != antes {
                escribir(&dir.join(NOMBRES), &fichas)?;
            }
        }
        Ok(())
    }
}
