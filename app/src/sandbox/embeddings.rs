//! Las pruebas de embeddings: unos documentos y unas preguntas, y en qué puesto deja cada modelo el documento que responde. Se
//! puntúa solo, sin que nadie mire las respuestas.
//!
//! Cada modelo quiere las preguntas y los documentos escritos a su manera (un prefijo delante): sin él busca mucho peor. Se
//! pone el que dice su ficha.

use std::io::{BufReader, Read, Seek, SeekFrom};
use std::path::Path;
use std::time::Instant;

use anyhow::{Context, Result, bail, ensure};
use serde_json::{Value, json};

use super::{HUECO, Prueba, Respuesta};

/// Los documentos se mandan de tantos en tantos.
const TANDA: usize = 8;

// ---------- Qué modelos son de embeddings ----------

#[derive(Debug, PartialEq)]
pub enum Clase {
    /// Escribe texto, o no se sabe.
    Otra,
    Embeddings,
    /// Puntúa parejas de pregunta y documento: no saca un vector de cada texto.
    Reordenador,
}

/// Lo dice la cabecera del GGUF: los que sacan un vector de cada texto declaran cómo juntan sus partes (`pooling_type`).
pub fn clase(f: &Path) -> Clase {
    leer_clase(f).unwrap_or(Clase::Otra)
}

fn leer_clase(f: &Path) -> Result<Clase> {
    let mut l = BufReader::new(std::fs::File::open(f)?);
    let mut magia = [0; 4];
    l.read_exact(&mut magia)?;
    ensure!(&magia == b"GGUF", "no es un GGUF");
    let version = entero(&mut l, 4)?;
    ensure!((2..=3).contains(&version), "versión desconocida");
    entero(&mut l, 8)?;
    for _ in 0..entero(&mut l, 8)?.min(4096) {
        let clave = cadena(&mut l)?;
        // Los datos del modelo van antes que su diccionario, que son megas.
        if clave.starts_with("tokenizer.") {
            break;
        }
        let tipo = entero(&mut l, 4)?;
        if clave.ends_with(".pooling_type") {
            return Ok(match entero(&mut l, medida(tipo)?)? {
                0 => Clase::Otra,
                4 => Clase::Reordenador,
                _ => Clase::Embeddings,
            });
        }
        saltar(&mut l, tipo)?;
    }
    Ok(Clase::Otra)
}

fn entero(l: &mut impl Read, bytes: usize) -> Result<u64> {
    let mut b = [0; 8];
    l.read_exact(&mut b[..bytes])?;
    Ok(u64::from_le_bytes(b))
}

fn cadena(l: &mut impl Read) -> Result<String> {
    let n = entero(l, 8)?;
    ensure!(n < 65_536, "cabecera rara");
    let mut b = vec![0; n as usize];
    l.read_exact(&mut b)?;
    Ok(String::from_utf8_lossy(&b).into_owned())
}

/// Lo que ocupa un valor suelto de cada tipo.
fn medida(tipo: u64) -> Result<usize> {
    Ok(match tipo {
        0 | 1 | 7 => 1,
        2 | 3 => 2,
        4..=6 => 4,
        10..=12 => 8,
        _ => bail!("tipo desconocido"),
    })
}

fn saltar(l: &mut (impl Read + Seek), tipo: u64) -> Result<()> {
    let bytes = match tipo {
        8 => entero(l, 8)?,
        9 => {
            let (de, n) = (entero(l, 4)?, entero(l, 8)?);
            if de == 8 {
                for _ in 0..n {
                    saltar(l, 8)?;
                }
                return Ok(());
            }
            n.checked_mul(medida(de)? as u64).context("cabecera rara")?
        }
        t => medida(t)? as u64,
    };
    l.seek(SeekFrom::Current(i64::try_from(bytes)?))?;
    Ok(())
}

/// Lo que va delante de las preguntas y de los documentos, por el nombre del modelo.
const PREFIJOS: [(&str, &str, &str); 8] = [
    ("embeddinggemma", "task: search result | query: ", "title: none | text: "),
    ("qwen3-embedding", "Instruct: Given a web search query, retrieve relevant passages that answer the query\nQuery:", ""),
    ("jina-embeddings-v5", "Query: ", "Document: "),
    ("v5-small-retrieval", "Query: ", "Document: "),
    ("v5-nano-retrieval", "Query: ", "Document: "),
    ("multilingual-e5", "query: ", "passage: "),
    ("nomic-embed", "search_query: ", "search_document: "),
    ("arctic-embed", "query: ", ""),
];

fn prefijos(modelo: &str) -> (&'static str, &'static str) {
    let m = modelo.to_lowercase().replace([' ', '_'], "-");
    PREFIJOS.iter().find(|(n, ..)| m.contains(n)).map_or(("", ""), |(_, q, d)| (q, d))
}

// ---------- Pasar la prueba ----------

pub struct Hecho {
    pub frio_s: f64,
    pub caliente_s: f64,
    /// Documentos por segundo.
    pub tps: f64,
    pub dimensiones: u32,
    pub respuestas: Vec<Respuesta>,
}

/// `inicio`: cuando el modelo ha empezado a cargar.
pub fn pasar(base: &str, modelo: &str, p: &Prueba, inicio: Instant, sigue: &dyn Fn() -> bool, hechos: &dyn Fn(usize)) -> Result<Hecho> {
    let (de_pregunta, de_documento) = prefijos(modelo);
    let pregunta = |t: &str| vec![format!("{de_pregunta}{}", p.prompt.replace(HUECO, t))];
    vectores(base, modelo, &pregunta(&p.textos[0].texto))?;
    let frio_s = inicio.elapsed().as_secs_f64();

    let desde = Instant::now();
    let mut documentos = Vec::new();
    for l in p.documentos.chunks(TANDA) {
        ensure!(sigue(), "parado");
        documentos.extend(vectores(base, modelo, &l.iter().map(|d| format!("{de_documento}{d}")).collect::<Vec<_>>())?);
    }
    let tps = documentos.len() as f64 / desde.elapsed().as_secs_f64().max(1e-6);

    let mut respuestas = Vec::new();
    for (n, t) in p.textos.iter().enumerate() {
        ensure!(sigue(), "parado");
        let desde = Instant::now();
        let v = vectores(base, modelo, &pregunta(&t.texto))?;
        respuestas.push(Respuesta { total_s: desde.elapsed().as_secs_f64(), orden: ordenar(&v[0], &documentos), ..Default::default() });
        hechos(n + 1);
    }
    let caliente_s = respuestas.iter().map(|r| r.total_s).sum::<f64>() / respuestas.len() as f64;
    Ok(Hecho { frio_s, caliente_s, tps, dimensiones: documentos.first().map_or(0, Vec::len) as u32, respuestas })
}

/// Los documentos, del que más se parece a la pregunta al que menos, con su parecido (de -1 a 1).
fn ordenar(pregunta: &[f64], documentos: &[Vec<f64>]) -> Vec<(u32, f64)> {
    let mut l: Vec<(u32, f64)> = documentos.iter().enumerate().map(|(i, d)| (i as u32, pregunta.iter().zip(d).map(|(a, b)| a * b).sum())).collect();
    l.sort_by(|a, b| b.1.total_cmp(&a.1));
    l.into_iter().map(|(i, s)| (i, (s * 1000.0).round() / 1000.0)).collect()
}

/// Los vectores de unos textos, de largo 1.
fn vectores(base: &str, modelo: &str, textos: &[String]) -> Result<Vec<Vec<f64>>> {
    let mut r = super::pasar::agente().post(format!("{base}/v1/embeddings")).send_json(json!({ "model": modelo, "input": textos })).context("no responde")?;
    let bien = r.status().is_success();
    let v: Value = r.body_mut().with_config().limit(200 << 20).read_json().context("la respuesta no se entiende")?;
    ensure!(bien, "{}", v["error"]["message"].as_str().unwrap_or("ha dado un error").chars().take(300).collect::<String>());
    let mut l: Vec<(u64, Vec<f64>)> = v["data"].as_array().into_iter().flatten().map(|d| (d["index"].as_u64().unwrap_or(0), d["embedding"].as_array().into_iter().flatten().filter_map(Value::as_f64).collect())).collect();
    l.sort_by_key(|x| x.0);
    ensure!(l.len() == textos.len(), "no ha devuelto un vector por texto");
    l.into_iter()
        .map(|(_, mut v)| {
            let largo = v.iter().map(|x| x * x).sum::<f64>().sqrt();
            ensure!(largo.is_finite() && largo > 0.0, "ha devuelto un vector vacío");
            v.iter_mut().for_each(|x| *x /= largo);
            Ok(v)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// La cabecera de un GGUF con una lista de palabras antes de lo que se busca.
    fn gguf(clave: &str, valor: u32) -> Vec<u8> {
        let s = |t: &str| [&(t.len() as u64).to_le_bytes(), t.as_bytes()].concat();
        let n = |x: u32| x.to_le_bytes().to_vec();
        [b"GGUF".to_vec(), n(3), 0u64.to_le_bytes().to_vec(), 3u64.to_le_bytes().to_vec(), s("general.architecture"), n(8), s("bert"), s("general.tags"), n(9), n(8), 2u64.to_le_bytes().to_vec(), s("a"), s("bcd"), s(clave), n(4), n(valor)].concat()
    }

    #[test]
    fn reconoce_los_de_embeddings() {
        let t = tempfile::tempdir().unwrap();
        let f = t.path().join("m.gguf");
        for (b, c) in [(gguf("bert.pooling_type", 1), Clase::Embeddings), (gguf("bert.pooling_type", 4), Clase::Reordenador), (gguf("bert.block_count", 12), Clase::Otra), (b"nada".to_vec(), Clase::Otra)] {
            std::fs::write(&f, b).unwrap();
            assert_eq!(clase(&f), c);
        }
    }

    #[test]
    fn ordena_por_parecido() {
        let d = [vec![0.0, 1.0], vec![1.0, 0.0], vec![0.6, 0.8]];
        assert_eq!(ordenar(&[1.0, 0.0], &d), [(1, 1.0), (2, 0.6), (0, 0.0)]);
    }

    #[test]
    fn cada_modelo_con_su_prefijo() {
        assert_eq!(prefijos("Qwen3-Embedding-0.6B-Q8_0").1, "");
        assert!(prefijos("embeddinggemma-300M-Q8_0").0.starts_with("task:") && prefijos("multilingual_e5-small").1.starts_with("passage"));
        assert_eq!(prefijos("bge-m3-q8_0"), ("", ""));
    }
}
