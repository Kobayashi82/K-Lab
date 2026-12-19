//! Los modelos del `config.yaml` de Llama-Swap: verlos, cambiar lo básico, añadir uno y quitarlo. Se edita el texto, y solo el
//! trozo de ese modelo, para no perder los comentarios. Antes de darlo por bueno se comprueba que los demás modelos y el
//! resto del archivo siguen diciendo exactamente lo mismo.

use std::ops::Range;

use anyhow::{Context, Result, anyhow, bail, ensure};
use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_yaml_ng::Value;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Modelo {
    pub id: String,
    /// Los otros nombres con que se pide.
    pub alias: Vec<String>,
    /// Su archivo, como lo dice la orden, sin la carpeta.
    pub archivo: Option<String>,
    /// Los tokens de contexto, si los dice la orden (los de Strata van en su perfil).
    pub contexto: Option<u32>,
    /// Los segundos sin uso tras los que se descarga.
    pub ttl: Option<u32>,
    /// Si la orden manda sus capas a la gráfica; sin decirlo, no se sabe.
    pub grafica: Option<bool>,
    /// Se añadió desde K-Lab.
    pub nuestro: bool,
}

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Cambios {
    #[serde(default)]
    pub contexto: Option<u32>,
    #[serde(default)]
    pub ttl: Option<u32>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Nuevo {
    pub id: String,
    /// Su GGUF, entero.
    pub archivo: String,
    /// El que le deja ver imágenes, si lo tiene.
    #[serde(default)]
    pub mmproj: Option<String>,
    pub contexto: u32,
    pub ttl: u32,
}

/// Lo que va encima de los que añade K-Lab: solo esos se pueden quitar.
const NUESTRO: &str = "  # Añadido desde K-Lab\n";
const CONTEXTO: &str = r"(?m)(^|\s)(-c|--ctx-size)(\s+)(\d+)";
const TTL: &str = r"(?m)^(    ttl:[ \t]*)(\d+)";
const CAPAS: &str = r"(?m)(?:^|\s)(?:-ngl|--n-gpu-layers|--gpu-layers)\s+(\d+)";
const ARCHIVO: &str = r#"(?m)(?:^|\s)(?:-m|--model)\s+(?:"([^"\n]+)"|(\S+))"#;

fn re(p: &str) -> Regex {
    Regex::new(p).expect("un patrón de este archivo")
}

/// Dónde está cada modelo en el texto: desde su nombre hasta su última línea (los comentarios que haya detrás son del siguiente).
fn bloques(t: &str) -> Vec<(String, Range<usize>)> {
    let nombre = re(r#"^  (?:"([^"]+)"|'([^']+)'|([^\s#"'][^#]*?)):\s*(?:#.*)?$"#);
    let mut v: Vec<(String, Range<usize>)> = Vec::new();
    let (mut pos, mut dentro, mut abierto) = (0, false, false);
    for l in t.split_inclusive('\n') {
        let (ini, s) = (pos, l.trim_end());
        pos += l.len();
        let vacia = s.trim().is_empty() || s.trim_start().starts_with('#');
        if !s.is_empty() && !s.starts_with([' ', '#']) {
            dentro = s.split('#').next().unwrap_or_default().trim_end() == "models:";
            abierto = false;
        } else if dentro && !vacia {
            if let Some(c) = nombre.captures(s) {
                let id = (1..=3).find_map(|i| c.get(i)).map_or("", |m| m.as_str()).to_string();
                v.push((id, ini..pos));
                abierto = true;
            } else if abierto && let Some(x) = v.last_mut() {
                x.1.end = pos;
            }
        }
    }
    v
}

fn yaml(t: &str) -> Result<Value> {
    serde_yaml_ng::from_str(t).map_err(|e| anyhow!("no es YAML válido: {e}"))
}

pub fn leer(t: &str) -> Result<Vec<Modelo>> {
    let y = yaml(t)?;
    let numero = |p: &str, b: &str, g: usize| re(p).captures(b).and_then(|c| c.get(g)?.as_str().parse().ok());
    let l: Vec<Modelo> = bloques(t)
        .into_iter()
        .map(|(id, r)| {
            let nuestro = t[..r.start].ends_with(NUESTRO);
            let b = &t[r];
            let alias = y["models"][id.as_str()]["aliases"].as_sequence().into_iter().flatten().filter_map(|a| a.as_str().map(str::to_string)).collect();
            let archivo = re(ARCHIVO).captures(b).and_then(|c| c.get(1).or(c.get(2)).map(|m| m.as_str().rsplit(['\\', '/']).next().unwrap_or_default().to_string()));
            Modelo { alias, archivo, contexto: numero(CONTEXTO, b, 4), ttl: numero(TTL, b, 2), grafica: numero(CAPAS, b, 1).map(|n| n > 0), nuestro, id }
        })
        .collect();
    let hay = y["models"].as_mapping().map_or(0, |m| m.len());
    ensure!(l.len() == hay, "hay {hay} modelos en el archivo y solo se entienden {}: edítalo a mano", l.len());
    Ok(l)
}

/// Que lo único que cambia es el modelo `id`.
fn solo_cambia(antes: &str, ahora: &str, id: &str) -> Result<()> {
    let sin = |t: &str| -> Result<Value> {
        let mut y = yaml(t)?;
        if let Some(m) = y.get_mut("models").and_then(Value::as_mapping_mut) {
            m.remove(id);
        }
        Ok(y)
    };
    ensure!(sin(antes)? == sin(ahora)?, "el cambio tocaría otras partes del archivo: no se ha guardado");
    leer(ahora).map(|_| ())
}

fn de(t: &str, id: &str) -> Result<Range<usize>> {
    bloques(t).into_iter().find(|b| b.0 == id).map(|b| b.1).with_context(|| format!("no está el modelo «{id}»"))
}

fn comprobar(contexto: Option<u32>, ttl: Option<u32>) -> Result<()> {
    ensure!(contexto.is_none_or(|c| (512..=1_048_576).contains(&c)), "el contexto va de 512 a 1048576 tokens");
    ensure!(ttl.is_none_or(|s| s <= 86_400), "el tiempo sin uso va de 0 a 86400 segundos");
    Ok(())
}

pub fn cambiar(t: &str, id: &str, c: &Cambios) -> Result<String> {
    comprobar(c.contexto, c.ttl)?;
    let r = de(t, id)?;
    let mut b = t[r.clone()].to_string();
    for (n, patron, pone, que) in [(c.contexto, CONTEXTO, "${1}${2}${3}", "el contexto"), (c.ttl, TTL, "${1}", "el tiempo sin uso")] {
        let Some(n) = n else { continue };
        let patron = re(patron);
        ensure!(patron.is_match(&b), "la orden de «{id}» no dice {que}: cámbialo en el archivo");
        b = patron.replace(&b, format!("{pone}{n}")).into_owned();
    }
    let sale = format!("{}{b}{}", &t[..r.start], &t[r.end..]);
    solo_cambia(t, &sale, id)?;
    Ok(sale)
}

/// El tiempo sin uso de los que tienen el de antes: los demás tienen uno propio.
pub fn cambiar_ttl(t: &str, antes: u32, ahora: u32) -> Result<String> {
    let mut sale = t.to_string();
    for m in leer(t)?.iter().filter(|m| m.ttl == Some(antes)) {
        sale = cambiar(&sale, &m.id, &Cambios { contexto: None, ttl: Some(ahora) })?;
    }
    Ok(sale)
}

/// Añade un modelo detrás del último. Usa las macros `server` y `common`, las de todos los de llama.cpp.
pub fn poner(t: &str, n: &Nuevo) -> Result<String> {
    comprobar(Some(n.contexto), Some(n.ttl))?;
    ensure!(re(r"^[a-z0-9][a-z0-9._-]{1,79}$").is_match(&n.id), "el nombre lleva minúsculas, números, puntos y guiones");
    let y = yaml(t)?;
    for m in ["server", "common"] {
        ensure!(y["macros"][m].is_string(), "al archivo le falta la macro «{m}»");
    }
    for f in std::iter::once(&n.archivo).chain(&n.mmproj) {
        // Van entre comillas dentro de la orden, y `${...}` es una macro.
        ensure!(f.to_lowercase().ends_with(".gguf") && !f.contains(['"', '\n', '\r']) && !f.contains("${"), "ese archivo no vale: {f}");
    }
    let l = leer(t)?;
    if l.iter().any(|m| m.id == n.id || m.alias.contains(&n.id)) {
        bail!("ya hay un modelo con ese nombre");
    }
    let fin = bloques(t).last().context("el archivo no tiene ningún modelo")?.1.end;
    let mmproj = n.mmproj.as_ref().map_or(String::new(), |m| format!("      --mmproj \"{m}\"\n"));
    let b = format!("\n{NUESTRO}  {}:\n    cmd: >\n      ${{server}}\n      -m \"{}\"\n{mmproj}      ${{common}}\n      -ngl 99\n      -c {}\n      --port ${{PORT}}\n    ttl: {}\n", n.id, n.archivo, n.contexto, n.ttl);
    let salto = if t[..fin].ends_with('\n') { "" } else { "\n" };
    let sale = format!("{}{salto}{b}{}", &t[..fin], &t[fin..]);
    solo_cambia(t, &sale, &n.id)?;
    Ok(sale)
}

pub fn quitar(t: &str, id: &str) -> Result<String> {
    let r = de(t, id)?;
    ensure!(t[..r.start].ends_with(NUESTRO), "ese modelo no se añadió desde K-Lab: quítalo en el archivo");
    // Con la línea en blanco que se le puso delante.
    let antes = &t[..r.start - NUESTRO.len()];
    let antes = if antes.ends_with("\n\n") { &antes[..antes.len() - 1] } else { antes };
    let sale = format!("{antes}{}", &t[r.end..]);
    solo_cambia(t, &sale, id)?;
    Ok(sale)
}

#[cfg(test)]
mod tests {
    use super::*;

    const T: &str = r#"includeAliasesInList: true
macros:
  server: '"E:\x\llama-server.exe"'
  common: -fa on
models:

  # ---------- Uno ----------
  uno:
    cmd: >
      ${server}
      -m "${models}\A B\Uno-Q4.gguf"
      -ngl 99
      -c 131072
      --port ${PORT}
    ttl: 600
    filters: &think
      stripParams: "x"

  # Comentario del dos
  # con -c 99 dentro
  "dos:raro":
    cmd: >
      ${server}
      -m C:\dos.gguf
      -ngl 0
      -c 4096
      --cache-type-k q8_0
    aliases:
      - traductor
    ttl: 0
    filters: *think
  strata:
    cmd: >
      python serve --port ${PORT}
    ttl: 60

# 32768
routing:
  router:
    use: group
"#;

    fn nuevo(id: &str) -> Nuevo {
        Nuevo { id: id.into(), archivo: r"E:\M\T.gguf".into(), mmproj: None, contexto: 8192, ttl: 300 }
    }

    #[test]
    fn lee_los_modelos() {
        let l = leer(T).unwrap();
        assert_eq!(l.iter().map(|m| m.id.as_str()).collect::<Vec<_>>(), ["uno", "dos:raro", "strata"]);
        assert_eq!((l[0].archivo.as_deref(), l[0].contexto, l[0].ttl, l[0].grafica), (Some("Uno-Q4.gguf"), Some(131072), Some(600), Some(true)));
        assert_eq!((l[1].archivo.as_deref(), l[1].contexto, l[1].grafica, l[1].alias.clone()), (Some("dos.gguf"), Some(4096), Some(false), vec!["traductor".to_string()]));
        assert_eq!((l[2].archivo.clone(), l[2].contexto, l[2].grafica), (None, None, None));
    }

    #[test]
    fn cambia_solo_el_suyo() {
        let s = cambiar(T, "dos:raro", &Cambios { contexto: Some(8192), ttl: Some(120) }).unwrap();
        assert_eq!(s, T.replace("-c 4096", "-c 8192").replace("ttl: 0\n", "ttl: 120\n"));
        assert!(cambiar(T, "strata", &Cambios { contexto: Some(8192), ttl: None }).is_err());
        assert!(cambiar(T, "nada", &Cambios::default()).is_err());
        assert!(cambiar(T, "uno", &Cambios { contexto: Some(10), ttl: None }).is_err());
    }

    #[test]
    fn el_tiempo_general_respeta_los_propios() {
        let s = cambiar_ttl(T, 600, 1200).unwrap();
        assert_eq!(leer(&s).unwrap().iter().map(|m| m.ttl).collect::<Vec<_>>(), [Some(1200), Some(0), Some(60)]);
    }

    #[test]
    fn pone_y_quita() {
        let s = poner(T, &nuevo("tres-1.5b")).unwrap();
        let l = leer(&s).unwrap();
        assert_eq!((l.len(), l[3].id.as_str(), l[3].contexto, l[3].ttl), (4, "tres-1.5b", Some(8192), Some(300)));
        assert!(s.contains("\n# 32768\nrouting:"));
        let q = quitar(&s, "tres-1.5b").unwrap();
        assert_eq!(q, T);
        assert!(l[3].nuestro && !l[0].nuestro);
        assert!(quitar(&s, "strata").is_err());
        for malo in ["uno", "traductor", "Con Espacio", "a:b"] {
            assert!(poner(T, &nuevo(malo)).is_err(), "{malo}");
        }
        assert!(poner(T, &Nuevo { archivo: "E:\\x\".gguf".into(), ..nuevo("x1") }).is_err());
        assert!(poner(T, &Nuevo { archivo: "E:\\x.exe".into(), ..nuevo("x1") }).is_err());
    }
}
