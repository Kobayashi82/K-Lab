//! Las pruebas de decidir: unos documentos y unas preguntas cerradas (sí o no, una de varias opciones o un nivel), las
//! mismas para todos. Se puntúan solas: qué ha acertado cada modelo y, en los que dan probabilidades, si se fía de sí
//! mismo cuando debe.
//!
//! Los modelos de decidir (Beveridge, Laya...) los lanza el Sandbox como a los de voz: un `motor.toml` con
//! `hace = "decidir"` y un servicio que responde a `/v1/decide`. Los de lenguaje responden en JSON, con la forma
//! obligada (llama.cpp no deja escribir otra cosa), para tener con qué compararlos.

use std::time::Instant;

use anyhow::{Context, Result, bail, ensure};
use serde_json::{Value, json};

use super::{Decision, Pregunta, Prueba, Respuesta, TipoPregunta};

const MAX_PREGUNTAS: usize = 16;
const MAX_OPCIONES: usize = 50;
const MAX_NIVELES: usize = 10;
const MAX_DOCUMENTO: usize = 20_000;

pub fn comprobar(p: &Prueba) -> Result<()> {
    ensure!((1..=MAX_PREGUNTAS).contains(&p.preguntas.len()), "hacen falta entre 1 y {MAX_PREGUNTAS} preguntas");
    for (i, q) in p.preguntas.iter().enumerate() {
        let n = i + 1;
        ensure!(!q.texto.trim().is_empty() && q.texto.chars().count() <= 500, "la pregunta {n} está vacía o pasa de 500 letras");
        match q.tipo {
            TipoPregunta::Sino => ensure!(q.opciones.is_empty(), "la pregunta {n} es de sí o no: no lleva opciones"),
            TipoPregunta::Elegir => ensure!((2..=MAX_OPCIONES).contains(&q.opciones.len()), "la pregunta {n} necesita entre 2 y {MAX_OPCIONES} opciones"),
            TipoPregunta::Nivel => ensure!((2..=MAX_NIVELES).contains(&q.opciones.len()), "la pregunta {n} necesita entre 2 y {MAX_NIVELES} niveles"),
        }
        for (k, o) in q.opciones.iter().enumerate() {
            ensure!(!o.clave.trim().is_empty() && o.clave.chars().count() <= 60, "en la pregunta {n} hay una opción sin nombre o de más de 60 letras");
            ensure!(o.descripcion.chars().count() <= 300, "en la pregunta {n} hay una descripción de más de 300 letras");
            ensure!(!q.opciones[..k].iter().any(|x| x.clave.trim().to_lowercase() == o.clave.trim().to_lowercase()), "en la pregunta {n} hay dos opciones que se llaman igual");
        }
    }
    ensure!(p.idioma.as_deref().is_none_or(|i| i.len() == 2 && i.bytes().all(|b| b.is_ascii_lowercase())), "el idioma son dos letras: es, en...");
    ensure!(p.textos.iter().all(|t| t.texto.chars().count() <= MAX_DOCUMENTO), "cada documento puede tener {MAX_DOCUMENTO} letras como mucho");
    for (d, t) in p.textos.iter().enumerate() {
        ensure!(t.correctas.is_empty() || t.correctas.len() == p.preguntas.len(), "al documento {} le faltan respuestas", d + 1);
        for (q, c) in p.preguntas.iter().zip(&t.correctas) {
            ensure!(c.is_empty() || claves(q).iter().any(|x| x == c), "el documento {} tiene una respuesta que no es de sus opciones: {c}", d + 1);
        }
        ensure!(t.imagenes.is_empty() && t.audio.is_none() && t.letra.is_empty() && t.buenos.is_empty(), "las de decidir solo llevan documentos");
    }
    ensure!(p.imagen.is_none() && p.segundos.is_none() && p.aumento.is_none() && p.muestra.is_none() && p.documentos.is_empty(), "las de decidir solo llevan documentos y preguntas");
    Ok(())
}

/// Las respuestas que caben, en su orden: en las de sí o no, primero sí.
pub fn claves(q: &Pregunta) -> Vec<String> {
    match q.tipo {
        TipoPregunta::Sino => vec!["si".into(), "no".into()],
        _ => q.opciones.iter().map(|o| o.clave.clone()).collect(),
    }
}

// ---------- Pasar la prueba ----------

pub struct Hecho {
    pub frio_s: f64,
    pub caliente_s: f64,
    /// Documentos por segundo.
    pub tps: f64,
    pub respuestas: Vec<Respuesta>,
}

/// Cómo se le pregunta a un modelo: uno de decidir o uno de lenguaje.
pub enum Como<'a> {
    Motor,
    Lenguaje { modelo: &'a str },
}

/// `inicio`: cuando el modelo ha empezado a cargar.
pub fn pasar(base: &str, como: &Como, p: &Prueba, inicio: Instant, sigue: &dyn Fn() -> bool, hechos: &dyn Fn(usize)) -> Result<Hecho> {
    let uno = |n: usize| {
        let mut r = Respuesta::default();
        let desde = Instant::now();
        let x = match como {
            Como::Motor => al_motor(base, p, &p.textos[n].texto),
            Como::Lenguaje { modelo } => al_de_lenguaje(base, modelo, p, &p.textos[n].texto, &mut r),
        };
        r.total_s = desde.elapsed().as_secs_f64();
        match x {
            Ok(d) => r.decisiones = d,
            Err(e) => r.error = Some(format!("{e:#}")),
        }
        r
    };
    let (mut respuestas, mut frio_s) = (Vec::new(), 0.0);
    for n in 0..p.textos.len() {
        let mut r = uno(n);
        if n == 0 {
            frio_s = inicio.elapsed().as_secs_f64();
            // El mismo, ya cargado: el tiempo que vale es este.
            if r.error.is_none() {
                r = uno(0);
            }
        }
        ensure!(sigue(), "parado");
        respuestas.push(r);
        hechos(n + 1);
    }
    if respuestas.iter().all(|r| r.error.is_some()) {
        bail!("no ha respondido a ninguno: {}", respuestas[0].error.as_deref().unwrap_or_default());
    }
    let bien: Vec<f64> = respuestas.iter().filter(|r| r.error.is_none()).map(|r| r.total_s).collect();
    let s: f64 = bien.iter().sum();
    Ok(Hecho { frio_s, caliente_s: s / bien.len() as f64, tps: if s > 0.0 { bien.len() as f64 / s } else { 0.0 }, respuestas })
}

/// Las preguntas como se las da K-Lab a un modelo de decidir (`decidir/servicio_decidir.py`).
fn para_el_motor(p: &Prueba) -> Value {
    json!(p.preguntas.iter().map(|q| json!({ "tipo": q.tipo, "texto": q.texto, "opciones": q.opciones })).collect::<Vec<_>>())
}

fn al_motor(base: &str, p: &Prueba, documento: &str) -> Result<Vec<Decision>> {
    let mut r = super::pasar::agente().post(format!("{base}/v1/decide")).send_json(json!({ "documento": documento, "preguntas": para_el_motor(p), "idioma": p.idioma })).context("no responde")?;
    let bien = r.status().is_success();
    let v: Value = r.body_mut().read_json().context("la respuesta no se entiende")?;
    ensure!(bien, "{}", v["error"]["message"].as_str().unwrap_or("ha dado un error").chars().take(300).collect::<String>());
    let l = v["respuestas"].as_array().context("la respuesta no trae las decisiones")?;
    ensure!(l.len() == p.preguntas.len(), "no ha respondido a todas las preguntas");
    p.preguntas
        .iter()
        .zip(l)
        .map(|(q, x)| {
            let pr: Vec<f64> = x["probabilidades"].as_array().into_iter().flatten().filter_map(Value::as_f64).collect();
            let c = claves(q);
            ensure!(pr.len() == c.len() && pr.iter().all(|x| x.is_finite() && *x >= 0.0), "las probabilidades no cuadran con las opciones");
            let mejor = pr.iter().enumerate().max_by(|a, b| a.1.total_cmp(b.1)).map_or(0, |(i, _)| i);
            Ok(Decision { eleccion: c[mejor].clone(), probabilidades: pr.iter().map(|x| (x * 10_000.0).round() / 10_000.0).collect() })
        })
        .collect()
}

/// Lo que se le pide a uno de lenguaje: el documento, las preguntas numeradas y lo que cabe en cada una.
fn prompt(p: &Prueba, documento: &str) -> String {
    let mut s = format!("Read the document and answer every question with one of its allowed values.\n\nDocument:\n<<<\n{documento}\n>>>\n\nQuestions:\n");
    for (i, q) in p.preguntas.iter().enumerate() {
        let (que, opciones): (&str, Vec<String>) = match q.tipo {
            TipoPregunta::Sino => ("yes or no", Vec::new()),
            TipoPregunta::Elegir => ("choose one", q.opciones.iter().map(|o| if o.descripcion.is_empty() { o.clave.clone() } else { format!("{}: {}", o.clave, o.descripcion) }).collect()),
            TipoPregunta::Nivel => ("choose one level, they go from lowest to highest", q.opciones.iter().map(|o| if o.descripcion.is_empty() { o.clave.clone() } else { format!("{}: {}", o.clave, o.descripcion) }).collect()),
        };
        s.push_str(&format!("q{} ({que}): {}\n", i + 1, q.texto));
        for o in opciones {
            s.push_str(&format!("  - {o}\n"));
        }
    }
    s
}

/// La forma que tiene que tener su respuesta: un valor de los que caben para cada pregunta.
fn esquema(p: &Prueba) -> Value {
    let mut props = serde_json::Map::new();
    for (i, q) in p.preguntas.iter().enumerate() {
        let caben: Vec<String> = if q.tipo == TipoPregunta::Sino { vec!["yes".into(), "no".into()] } else { claves(q) };
        props.insert(format!("q{}", i + 1), json!({ "type": "string", "enum": caben }));
    }
    let todas: Vec<String> = (1..=p.preguntas.len()).map(|i| format!("q{i}")).collect();
    json!({ "type": "object", "properties": props, "required": todas, "additionalProperties": false })
}

fn al_de_lenguaje(base: &str, modelo: &str, p: &Prueba, documento: &str, r: &mut Respuesta) -> Result<Vec<Decision>> {
    let cuerpo = json!({
        "model": modelo,
        "messages": [
            { "role": "system", "content": "You answer closed questions about a document. Reply only with the JSON object." },
            { "role": "user", "content": prompt(p, documento) },
        ],
        "stream": true,
        "stream_options": { "include_usage": true },
        "temperature": 0.0,
        "seed": 1,
        "max_tokens": 64 + 48 * p.preguntas.len(),
        "cache_prompt": false,
        "chat_template_kwargs": { "enable_thinking": false },
        "response_format": { "type": "json_schema", "json_schema": { "name": "respuestas", "strict": true, "schema": esquema(p) } },
    });
    super::pasar::conversar(base, &cuerpo, r)?;
    leer_json(p, &r.texto)
}

/// Lo que ha respondido uno de lenguaje, pregunta a pregunta. La que falta o no vale se queda sin responder.
fn leer_json(p: &Prueba, texto: &str) -> Result<Vec<Decision>> {
    let t = texto.trim().trim_start_matches("```json").trim_start_matches("```").trim_end_matches("```").trim();
    let v: Value = serde_json::from_str(t).context("no ha respondido en JSON")?;
    Ok(p.preguntas
        .iter()
        .enumerate()
        .map(|(i, q)| {
            let dicho = v[format!("q{}", i + 1)].as_str().unwrap_or_default().trim();
            let eleccion = match (q.tipo, dicho.to_lowercase().as_str()) {
                (TipoPregunta::Sino, "yes" | "si" | "sí" | "true") => "si".into(),
                (TipoPregunta::Sino, "no" | "false") => "no".into(),
                (TipoPregunta::Sino, _) => String::new(),
                _ => claves(q).into_iter().find(|c| c.to_lowercase() == dicho.to_lowercase()).unwrap_or_default(),
            };
            Decision { eleccion, probabilidades: Vec::new() }
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn prueba() -> Prueba {
        serde_json::from_value(json!({
            "tipo": "decidir", "nombre": "a", "prompt": "{texto}",
            "preguntas": [
                { "tipo": "sino", "texto": "¿Pide que le devuelvan el dinero?" },
                { "tipo": "elegir", "texto": "¿Qué departamento?", "opciones": [{ "clave": "facturación", "descripcion": "cobros" }, { "clave": "técnico" }] },
                { "tipo": "nivel", "texto": "¿Qué urgencia?", "opciones": [{ "clave": "baja" }, { "clave": "media" }, { "clave": "alta" }] },
            ],
            "textos": [{ "texto": "Me habéis cobrado dos veces.", "correctas": ["si", "facturación", ""] }],
        }))
        .unwrap()
    }

    #[test]
    fn que_pruebas_valen() {
        let p = prueba();
        p.comprobar().unwrap();
        let mal = |f: &dyn Fn(&mut Prueba)| {
            let mut q = prueba();
            f(&mut q);
            q.comprobar().is_err()
        };
        assert!(mal(&|q| q.textos[0].correctas[1] = "ventas".into()));
        assert!(mal(&|q| q.textos[0].correctas.truncate(2)));
        assert!(mal(&|q| q.preguntas[1].opciones.truncate(1)));
        assert!(mal(&|q| q.preguntas[1].opciones[1].clave = "FACTURACIÓN".into()));
        assert!(mal(&|q| q.preguntas[2].opciones[1].clave = "Baja".into()));
        assert!(mal(&|q| q.preguntas[0].opciones = q.preguntas[2].opciones.clone()));
        assert!(mal(&|q| q.preguntas.clear()));
        assert!(mal(&|q| q.textos[0].buenos = vec![0]));
        // Sin respuestas también vale: solo no se puntúa.
        let mut q = prueba();
        q.textos[0].correctas.clear();
        q.comprobar().unwrap();
    }

    #[test]
    fn la_huella_no_mira_las_respuestas_buenas() {
        let mut q = prueba();
        q.textos[0].correctas[0] = "no".into();
        assert_eq!(q.huella(), prueba().huella());
        q.preguntas[0].texto = "¿Otra?".into();
        assert_ne!(q.huella(), prueba().huella());
    }

    #[test]
    fn lo_que_responde_uno_de_lenguaje() {
        let p = prueba();
        let d = leer_json(&p, "```json\n{\"q1\": \"yes\", \"q2\": \"Técnico\", \"q3\": \"muy alta\"}\n```").unwrap();
        assert_eq!(d.iter().map(|x| x.eleccion.as_str()).collect::<Vec<_>>(), ["si", "técnico", ""]);
        assert!(leer_json(&p, "no sé").is_err());
        let e = esquema(&p);
        assert_eq!(e["properties"]["q1"]["enum"], json!(["yes", "no"]));
        assert_eq!(e["required"], json!(["q1", "q2", "q3"]));
        let t = prompt(&p, "DOC");
        assert!(t.contains("DOC") && t.contains("  - facturación: cobros") && t.contains("q3 (choose one level"));
    }
}
