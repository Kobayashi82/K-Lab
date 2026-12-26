//! Lo propio de las pruebas de vídeo: dónde van el prompt, el tamaño, la duración y las imágenes del principio y del final.
//!
//! Hay dos clases de flujo. Los de nodos sueltos (LTX) llevan sus medidas en casillas con título (`Width`, `Height`,
//! `Duration`). El Extender de MiniMax H3 lo lleva todo dentro de un nodo, que guarda a medio hacer lo que genera con el número
//! del suyo: se le cambia, para no pisar el proyecto que el usuario tenga a medias. MiniMax H3 con el nodo de ComfyUI es de los
//! primeros, pero quiere el prompt con su cabecera, como en K-Studio (`estudio/video.py`).

use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail, ensure};
use serde_json::{Value, json};

use super::{Flujo, Grafo, SALIDA, arriba, cargas, casilla_del_prompt, enlace};
use crate::sandbox::huella_de;

const EXTENDER: &str = "MiniMaxH3Extender";
const MINIMAX: &str = "MiniMaxH3ImageToVideo";
const EXPORTA: &str = "MiniMaxH3MotionContextDiskFinalDecode";
const NODOS: &str = r"ComfyUI\custom_nodes";

pub struct Caso<'a> {
    pub prompt: &'a str,
    pub semilla: u64,
    pub ancho: u32,
    pub alto: u32,
    pub segundos: u32,
    /// Ninguna, la del principio, o la del principio y la del final: como las nombra `LoadImage`, y la huella entera del
    /// archivo, que es como las nombra el Extender.
    pub imagenes: &'a [(String, String)],
    /// Donde puede escribir el Extender.
    pub salida: &'a Path,
}

/// Por qué no vale un flujo para vídeos que parten de tantas imágenes.
pub fn motivo(clases: &[String], titulos: &[String], imagenes: usize) -> Option<&'static str> {
    let tiene = |x: &str| clases.iter().any(|y| y.contains(x));
    let cargas = clases.iter().filter(|x| *x == "LoadImage").count();
    if !["SaveVideo", "CreateVideo", "VideoCombine", EXTENDER].iter().any(|x| tiene(x)) {
        return Some("no hace vídeo");
    }
    if tiene("LoadVideo") {
        return Some("parte de un vídeo ya hecho");
    }
    if tiene(EXTENDER) {
        return None;
    }
    match (cargas, imagenes) {
        (0, 1..) => Some("no parte de ninguna imagen"),
        (1, 0) => Some("necesita la imagen del principio"),
        (1, 2) => Some("no admite la imagen del final"),
        (2, 0 | 1) => Some("necesita la imagen del principio y la del final"),
        (3.., _) => Some("no se sabe qué imagen es cada una"),
        _ if !titulos.iter().any(|t| t.trim().eq_ignore_ascii_case("duration")) => Some("no se sabe dónde va la duración"),
        _ => None,
    }
}

/// El flujo con el caso puesto y el vídeo como única salida.
pub fn poner(f: &Flujo, caso: &Caso) -> Result<Grafo> {
    let mut g = f.g.clone();
    let extender = g.iter().find(|(_, n)| n["class_type"] == EXTENDER).map(|(i, _)| i.clone());
    let video = match &extender {
        Some(i) => del_extender(&mut g, i, caso)?,
        None => de_nodos(&mut g, caso)?,
    };
    let mut suyos = Vec::new();
    arriba(&g, enlace(&video).context("no se sabe cuál es el vídeo que da el flujo")?, &[], &mut suyos);
    let mut n: Grafo = g.iter().filter(|(k, _)| suyos.contains(&k.as_str())).map(|(k, v)| (k.clone(), v.clone())).collect();
    let ajena = n.values().any(|x| x["class_type"] == "LoadImage" && !caso.imagenes.iter().any(|(i, _)| x["inputs"]["image"] == i.as_str()));
    ensure!(!ajena, "el flujo usa una imagen que K-Lab no sabe cambiar");
    n.insert(SALIDA.into(), json!({ "class_type": "SaveVideo", "inputs": { "video": video, "filename_prefix": format!("{}/v", super::ENTRADA), "format": "auto", "format.codec": "auto", "codec": "auto" } }));
    Ok(n)
}

fn de_nodos(g: &mut Grafo, caso: &Caso) -> Result<Value> {
    let video = g.values().find(|n| n["class_type"] == "SaveVideo").map(|n| n["inputs"]["video"].clone()).context("no se sabe cuál es el vídeo que da el flujo")?;
    let ultimo = enlace(&video).context("no se sabe cuál es el vídeo que da el flujo")?.to_string();
    let (nodo, casilla) = casilla_del_prompt(g, &ultimo).context("no se sabe dónde va el prompt en ese flujo")?;
    let minimax = g.values().any(|n| n["class_type"] == MINIMAX);
    g[&nodo]["inputs"][&casilla] = if minimax { con_cabecera(caso.prompt, caso.imagenes.len(), caso.segundos) } else { caso.prompt.to_string() }.into();
    for (titulo, valor) in [("width", caso.ancho), ("height", caso.alto), ("duration", caso.segundos)] {
        let n = g.values_mut().find(|n| n["class_type"] == "PrimitiveInt" && n["_meta"]["title"].as_str().is_some_and(|t| t.trim().eq_ignore_ascii_case(titulo)));
        n.with_context(|| format!("no se sabe dónde va «{titulo}» en ese flujo"))?["inputs"]["value"] = valor.into();
    }
    for n in g.values_mut().filter_map(|n| n["inputs"].as_object_mut()) {
        for (_, v) in n.iter_mut().filter(|(k, v)| matches!(k.as_str(), "seed" | "noise_seed") && v.is_number()) {
            *v = caso.semilla.into();
        }
    }
    let cargan = cargas(g, &ultimo);
    ensure!(cargan.len() == caso.imagenes.len(), "el flujo no parte de las mismas imágenes que la prueba");
    let orden = if cargan.len() < 2 { cargan } else { principio_y_final(g)? };
    for (nodo, (imagen, _)) in orden.iter().zip(caso.imagenes) {
        g[nodo]["inputs"]["image"] = imagen.as_str().into();
    }
    Ok(video)
}

/// El prompt como lo quiere MiniMax: en qué momento va cada imagen y el campo en el que se cuenta lo que pasa. El que ya venga
/// escrito a su manera se deja. https://docs.comfy.org/tutorials/video/minimax/minimax-h3-prompt-guide
fn con_cabecera(prompt: &str, imagenes: usize, segundos: u32) -> String {
    static CAMPO: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| regex::Regex::new(r"(?im)^\s*integrated_multimodal_description:").unwrap());
    static PLANO: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| regex::Regex::new(r"(?i)\[Shot (\d+)\]").unwrap());
    let prompt = prompt.trim();
    let cuerpo = if CAMPO.is_match(prompt) {
        prompt.to_string()
    } else {
        let plano = if PLANO.find(prompt).is_some_and(|m| m.start() == 0) { "" } else { "[Shot 1] " };
        format!("integrated_multimodal_description: {plano}{prompt}")
    };
    if imagenes == 0 || cuerpo.contains("target video") {
        return cuerpo;
    }
    if imagenes == 1 {
        return format!("For the target video, at 0.00 seconds into the target video, <Picture 1> (from [Shot 1]) is fully referenced.\n\n{cuerpo}");
    }
    // Lo que dura de verdad: a 24 por segundo, los fotogramas van en grupos de 17, y 5 más.
    let n = (segundos * 24).max(5);
    let dura = f64::from(n + (22 - n % 17) % 17) / 24.0;
    let ultimo = PLANO.captures_iter(&cuerpo).filter_map(|c| c[1].parse::<u32>().ok()).max().unwrap_or(1);
    format!(
        "How the reference pictures align with the target video — Picture 1 (from Shot 1) aligns with the 0.00-second mark of the target video; Picture 2 (from Shot {ultimo}) aligns with the {dura:.2}-second mark of the target video.\n\n{cuerpo}"
    )
}

/// Qué nodo carga la imagen del principio y cuál la del final: lo dice la entrada por la que van o el fotograma en el que se ponen.
fn principio_y_final(g: &Grafo) -> Result<Vec<String>> {
    let por = |n: &Value, k: &str| cargas(g, enlace(&n["inputs"][k])?).into_iter().next();
    if let Some((a, b)) = g.values().find_map(|n| Some((por(n, "first_frame")?, por(n, "last_frame")?))).filter(|(a, b)| a != b) {
        return Ok(vec![a, b]);
    }
    let en = |al_final: bool| {
        let suyos = g.values().filter(|n| n["inputs"]["frame_idx"].as_i64().is_some_and(|i| if al_final { i < 0 } else { i == 0 }));
        suyos.filter_map(|n| cargas(g, enlace(&n["inputs"]["image"])?).into_iter().next()).next()
    };
    match (en(false), en(true)) {
        (Some(a), Some(b)) if a != b => Ok(vec![a, b]),
        _ => bail!("no se sabe qué imagen es la del principio y cuál la del final"),
    }
}

fn del_extender(g: &mut Grafo, id: &str, caso: &Caso) -> Result<Value> {
    // MiniMax quiere el prompt con una cabecera («…description: [Shot 1]»): la que lleve el flujo se deja.
    static CABECERA: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| regex::Regex::new(r"^\s*\w+:\s*\[Shot 1\]\s*").unwrap());
    let mut nodo = g.remove(id).context("falta el nodo de MiniMax")?;
    let i = &mut nodo["inputs"];
    let proyecto: Value = serde_json::from_str(i["clips_json"].as_str().unwrap_or_default()).context("el proyecto de MiniMax no se entiende")?;
    let mut clip = proyecto["clips"][0].clone();
    ensure!(clip.is_object(), "el proyecto de MiniMax no tiene ningún clip");
    let cabecera = clip["prompt"].as_str().and_then(|p| CABECERA.find(p)).map_or("", |m| m.as_str()).to_string();
    let suma = huella_de(format!("{}|{}|{:?}|{}x{}|{}", caso.prompt, caso.semilla, caso.imagenes, caso.ancho, caso.alto, caso.segundos).as_bytes(), 6);
    for (k, v) in [
        ("id", json!(format!("clip_{SALIDA}{suma}"))),
        ("prompt", json!(format!("{cabecera}{}", caso.prompt))),
        ("seed", json!(caso.semilla)),
        ("seed_mode", json!("fixed")),
        ("duration", json!(caso.segundos)),
        ("validated", json!(false)),
        ("first_source", json!("manual")),
        ("guides", json!([])),
        ("first_frame", referencia(caso.imagenes.first())),
        ("last_frame", referencia(caso.imagenes.get(1))),
    ] {
        clip[k] = v;
    }
    i["clips_json"] = json!({ "version": proyecto["version"], "generation_mode": "fl2va", "motion_context": false, "clips": [clip] }).to_string().into();
    for (k, v) in [("generation_mode", json!("fl2va")), ("motion_context", json!(false)), ("resolution_mode", json!("manual")), ("width", json!(caso.ancho)), ("height", json!(caso.alto))] {
        i[k] = v;
    }
    let nuevo = format!("{SALIDA}{suma}");
    let (exporta, n) = g.iter_mut().find(|(_, n)| n["class_type"] == EXPORTA && enlace(&n["inputs"]["cache"]) == Some(id)).context("al flujo de MiniMax le falta el nodo que saca el vídeo")?;
    n["inputs"]["cache"][0] = nuevo.as_str().into();
    n["inputs"]["output_directory"] = caso.salida.display().to_string().into();
    for k in ["auto_save_project", "save_individual_clips"] {
        n["inputs"][k] = false.into();
    }
    let video = json!([exporta, 0]);
    g.insert(nuevo, nodo);
    Ok(video)
}

fn referencia(i: Option<&(String, String)>) -> Value {
    i.map_or(Value::Null, |(nombre, huella)| json!({ "id": huella, "original_name": nombre }))
}

/// La carpeta en la que guarda sus cosas el Extender, si está instalado.
fn cache(comfyui: &Path) -> Option<PathBuf> {
    let mut nodos = std::fs::read_dir(comfyui.join(NODOS)).ok()?.flatten().map(|e| e.path());
    nodos.find(|p| p.join("extender.py").is_file() && p.join("fl2va_engine.py").is_file()).map(|p| p.join("cache"))
}

/// Le deja una imagen al Extender. Devuelve la ruta si no la tenía ya, para quitarla al acabar.
pub fn dejar_imagen(comfyui: &Path, huella: &str, bytes: &[u8]) -> Result<Option<PathBuf>> {
    let Some(d) = cache(comfyui).map(|c| c.join("_refs")) else { return Ok(None) };
    let f = d.join(format!("{huella}.png"));
    if f.is_file() {
        return Ok(None);
    }
    std::fs::create_dir_all(&d)?;
    std::fs::write(&f, bytes)?;
    Ok(Some(f))
}

/// Quita lo que el Extender ha dejado a medias de las pruebas. Lo del usuario lleva el número de su nodo.
pub fn limpiar(comfyui: &Path) {
    let suyo = format!("chain_extender_{SALIDA}");
    for e in cache(comfyui).and_then(|c| std::fs::read_dir(c).ok()).into_iter().flatten().flatten().filter(|e| e.file_name().to_string_lossy().starts_with(&suyo)) {
        let _ = if e.path().is_dir() { std::fs::remove_dir_all(e.path()) } else { std::fs::remove_file(e.path()) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn flujo(v: Value) -> Flujo {
        Flujo { g: v.as_object().unwrap().clone(), libres: vec![] }
    }

    fn con(f: &Flujo, n: usize) -> Result<Grafo> {
        let i: Vec<_> = ["a", "b"][..n].iter().map(|x| (x.to_string(), format!("h{x}"))).collect();
        poner(f, &Caso { prompt: "un gato", semilla: 7, ancho: 1344, alto: 768, segundos: 3, imagenes: &i, salida: Path::new(r"C:\s") })
    }

    fn ltx() -> Flujo {
        let t = |x: &str| json!({ "title": x });
        flujo(json!({
            "1": { "class_type": "SaveVideo", "inputs": { "video": ["2", 0] } },
            "2": { "class_type": "CreateVideo", "inputs": { "images": ["3", 0] } },
            "3": { "class_type": "Sampler", "inputs": { "noise_seed": 5, "latent": ["4", 0], "positive": ["9", 0], "negative": ["10", 0] } },
            "4": { "class_type": "LTXVAddGuide", "inputs": { "frame_idx": -1, "image": ["20", 0], "latent": ["5", 0] } },
            "5": { "class_type": "LTXVAddGuide", "inputs": { "frame_idx": 0, "image": ["21", 0], "latent": ["6", 0] } },
            "6": { "class_type": "EmptyLTXVLatentVideo", "inputs": { "width": ["11", 0], "height": ["12", 0], "length": ["13", 0] } },
            "9": { "class_type": "CLIPTextEncode", "inputs": { "text": ["14", 0] } },
            "10": { "class_type": "CLIPTextEncode", "inputs": { "text": "feo" } },
            "11": { "class_type": "PrimitiveInt", "inputs": { "value": ["40", 0] }, "_meta": t("Width") },
            "12": { "class_type": "PrimitiveInt", "inputs": { "value": 720 }, "_meta": t("height") },
            "13": { "class_type": "PrimitiveInt", "inputs": { "value": 5 }, "_meta": t("Duration") },
            "14": { "class_type": "PrimitiveStringMultiline", "inputs": { "value": "" } },
            "20": { "class_type": "LoadImage", "inputs": { "image": "suya.png" } },
            "21": { "class_type": "LoadImage", "inputs": { "image": "otra.png" } },
            "40": { "class_type": "ResolutionSelector", "inputs": {} },
        }))
    }

    #[test]
    fn pone_un_flujo_de_nodos() {
        let n = con(&ltx(), 2).unwrap();
        assert_eq!((&n["11"]["inputs"]["value"], &n["12"]["inputs"]["value"], &n["13"]["inputs"]["value"]), (&json!(1344), &json!(768), &json!(3)));
        assert_eq!((&n["21"]["inputs"]["image"], &n["20"]["inputs"]["image"]), (&json!("a"), &json!("b")));
        assert_eq!((&n["14"]["inputs"]["value"], &n["10"]["inputs"]["text"], &n["3"]["inputs"]["noise_seed"]), (&json!("un gato"), &json!("feo"), &json!(7)));
        assert!(!n.contains_key("1") && !n.contains_key("40") && n[SALIDA]["inputs"]["video"] == json!(["2", 0]));
        assert!(con(&ltx(), 1).is_err());
    }

    #[test]
    fn pone_minimax_con_el_nodo_de_comfyui() {
        let t = |x: &str| json!({ "title": x });
        // La del final, antes que la del principio: el orden lo dicen las entradas.
        let f = flujo(json!({
            "1": { "class_type": "SaveVideo", "inputs": { "video": ["2", 0] } },
            "2": { "class_type": "CreateVideo", "inputs": { "images": ["3", 0] } },
            "3": { "class_type": "SamplerCustomAdvanced", "inputs": { "noise": ["8", 0], "guider": ["7", 0], "latent_image": ["4", 1] } },
            "4": { "class_type": MINIMAX, "inputs": { "prompt": ["9", 0], "width": ["11", 0], "height": ["12", 0], "length": ["13", 0], "last_frame": ["20", 0], "first_frame": ["21", 0] } },
            "7": { "class_type": "BasicGuider", "inputs": { "conditioning": ["4", 0] } },
            "8": { "class_type": "RandomNoise", "inputs": { "noise_seed": 5 } },
            "9": { "class_type": "PrimitiveStringMultiline", "inputs": { "value": "" }, "_meta": t("Prompt") },
            "11": { "class_type": "PrimitiveInt", "inputs": { "value": 1344 }, "_meta": t("Width") },
            "12": { "class_type": "PrimitiveInt", "inputs": { "value": 768 }, "_meta": t("Height") },
            "13": { "class_type": "PrimitiveInt", "inputs": { "value": 5 }, "_meta": t("Duration") },
            "20": { "class_type": "LoadImage", "inputs": { "image": "suya.png" } },
            "21": { "class_type": "LoadImage", "inputs": { "image": "otra.png" } },
        }));
        let n = con(&f, 2).unwrap();
        assert_eq!((&n["21"]["inputs"]["image"], &n["20"]["inputs"]["image"], &n["8"]["inputs"]["noise_seed"]), (&json!("a"), &json!("b"), &json!(7)));
        let p = n["9"]["inputs"]["value"].as_str().unwrap();
        assert!(p.contains("Picture 2 (from Shot 1) aligns with the 3.04-second mark") && p.ends_with("\n\nintegrated_multimodal_description: [Shot 1] un gato"));
        // LTX no la lleva.
        assert_eq!(con(&ltx(), 2).unwrap()["14"]["inputs"]["value"], "un gato");
    }

    #[test]
    fn la_cabecera_de_minimax() {
        assert_eq!(con_cabecera(" a ", 0, 5), "integrated_multimodal_description: [Shot 1] a");
        assert!(con_cabecera("a", 1, 5).ends_with("is fully referenced.\n\nintegrated_multimodal_description: [Shot 1] a"));
        let dos = con_cabecera("[Shot 1] a [Shot 2] b", 2, 5);
        assert!(dos.contains("Picture 2 (from Shot 2) aligns with the 5.17-second mark") && dos.matches("[Shot 1]").count() == 1);
        let suyo = "For the target video, x\n\nintegrated_multimodal_description: [Shot 1] a\n\noverall_soundscape: N/A";
        assert_eq!(con_cabecera(suyo, 1, 5), suyo);
    }

    #[test]
    fn pone_el_de_minimax() {
        let clips = json!({ "version": 2, "clips": [{ "id": "clip_1", "prompt": "integrated_multimodal_description: [Shot 1] Una casa", "seed": 1, "loras": ["x"], "last_frame": { "id": "suya" } }], "mode_clips": {} });
        let f = flujo(json!({
            "2": { "class_type": EXPORTA, "inputs": { "cache": ["61", 0], "output_directory": "Videos", "auto_save_project": true } },
            "61": { "class_type": EXTENDER, "inputs": { "clips_json": clips.to_string(), "generation_mode": "ref2va", "resolution_mode": "auto_from_ref", "fl2va_model": ["3", 0] } },
            "3": { "class_type": "UNETLoader", "inputs": {} },
        }));
        let n = con(&f, 1).unwrap();
        // Otro número de nodo: lo que guarda no es lo del usuario.
        assert!(!n.contains_key("61") && n.contains_key("3"));
        let id = enlace(&n["2"]["inputs"]["cache"]).unwrap();
        assert!(id.starts_with(SALIDA) && n["2"]["inputs"]["output_directory"] == r"C:\s" && n["2"]["inputs"]["auto_save_project"] == false);
        let i = &n[id]["inputs"];
        assert_eq!((&i["generation_mode"], &i["resolution_mode"], &i["width"]), (&json!("fl2va"), &json!("manual"), &json!(1344)));
        let p: Value = serde_json::from_str(i["clips_json"].as_str().unwrap()).unwrap();
        let c = &p["clips"][0];
        assert_eq!((c["prompt"].as_str().unwrap(), &c["seed"], &c["duration"]), ("integrated_multimodal_description: [Shot 1] un gato", &json!(7), &json!(3)));
        assert_eq!((&c["first_frame"]["id"], &c["last_frame"], &c["loras"][0]), (&json!("ha"), &Value::Null, &json!("x")));
    }

    #[test]
    fn por_que_no_vale() {
        let m = |c: &[&str], n| motivo(&c.iter().map(|x| x.to_string()).collect::<Vec<_>>(), &["Duration".into()], n);
        assert_eq!((m(&["SaveVideo"], 0), m(&["SaveVideo", "LoadImage"], 1), m(&["SaveVideo", "LoadImage", "LoadImage"], 2)), (None, None, None));
        assert!(m(&["SaveVideo"], 1).is_some() && m(&["SaveVideo", "LoadImage"], 0).is_some() && m(&["SaveVideo", "LoadImage", "LoadImage"], 1).is_some());
        assert!((0..3).all(|n| m(&[EXTENDER], n).is_none()));
        assert_eq!((m(&["SaveImage"], 0), m(&["SaveVideo", "LoadVideo"], 0)), (Some("no hace vídeo"), Some("parte de un vídeo ya hecho")));
    }
}
