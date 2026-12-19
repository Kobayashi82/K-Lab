//! Las pruebas sin instrucción: quitar el fondo y ampliar. Los flujos que hacen eso suelen llevar varios modelos dentro, y cada
//! uno se prueba como si fuera un flujo aparte: los que se eligen con un interruptor (Steppe o SeedVR2) y los que se eligen de
//! una lista (los BiRefNet que haya en el disco). La variante va detrás de la clave: `flujo:<archivo>#SeedVR2=si`.

use anyhow::{Context, Result, bail, ensure};
use serde_json::{Value, json};

use super::{Flujo, Grafo, SALIDA, Tipo, arriba, cargas, enlace, imagen_final};

/// Los interruptores de los flujos que eligen entre dos modelos: cómo se llama cada uno. El que no tiene nombre ya sale en otro
/// flujo.
const INTERRUPTORES: [(&str, &str, Option<&str>); 2] = [("SeedVR2", "SeedVR2", Some("Steppe")), ("RMBG 3.0", "RMBG 3.0", None)];
/// El que dice si se amplía 4 veces o 2.
const POR_CUATRO: &str = "4x";
const CARGA_FONDO: &str = "LoadBackgroundRemovalModel";

/// Las pruebas que son solo una imagen.
pub fn sin_instruccion(t: Tipo) -> bool {
    matches!(t, Tipo::Fondo | Tipo::Ampliar)
}

/// Un nodo de fuera con una casilla de sí o no que se llame así, y su sitio entre los valores.
fn interruptor(v: &Value, nombre: &str) -> Option<(usize, usize)> {
    v["nodes"].as_array()?.iter().enumerate().find_map(|(i, n)| {
        let casillas: Vec<&str> = n["inputs"].as_array()?.iter().filter_map(|x| x["widget"]["name"].as_str()).collect();
        let k = casillas.iter().position(|c| *c == nombre)?;
        // Si no casan uno a uno, no se sabe cuál es el suyo.
        (n["widgets_values"].as_array()?.len() == casillas.len() && n["widgets_values"][k].is_boolean()).then_some((i, k))
    })
}

fn encender(v: &mut Value, nombre: &str, si: bool) -> Result<()> {
    let (i, k) = interruptor(v, nombre).with_context(|| format!("el flujo ya no tiene el interruptor «{nombre}»"))?;
    let n = &mut v["nodes"][i];
    n["widgets_values"][k] = si.into();
    if n["widgets_values_named"].is_object() {
        n["widgets_values_named"][nombre] = si.into();
    }
    Ok(())
}

/// Por qué no vale un flujo; `c`, las clases de sus nodos. Nada, si vale.
pub fn motivo(nombre: &str, v: &Value, c: &[String], tipo: Tipo, aumento: u32) -> Option<&'static str> {
    let tiene = |l: &[&str]| c.iter().any(|x| l.iter().any(|y| x.contains(y)));
    let nombre = nombre.to_lowercase();
    let cargan = c.iter().filter(|x| *x == "LoadImage").count();
    if cargan == 0 {
        Some("no parte de ninguna imagen")
    } else if cargan > 1 {
        Some("parte de varias imágenes")
    } else if tipo == Tipo::Fondo {
        (!tiene(&["RemoveBackground", "RemBG", "RMBG"]) && !nombre.contains("remove background")).then_some("no quita el fondo")
    } else if !tiene(&["SteppeUpscale", "SeedVR2", "ImageUpscaleWithModel"]) && !nombre.contains("upscale") {
        Some("no amplía la imagen")
    } else if aumento > 2 && interruptor(v, POR_CUATRO).is_none() && c.iter().any(|x| x == "ResizeImageMaskNode") {
        Some("llega a 4 megapíxeles: solo vale para ampliar 2 veces")
    } else {
        None
    }
}

/// Las variantes de un flujo que vale: lo que va detrás de su clave y cómo se llama cada una. Vacío: el flujo tal cual.
/// `fondos`: los modelos de quitar el fondo que hay en el disco.
pub fn de(v: &Value, c: &[String], fondos: &[String]) -> Vec<(String, String)> {
    if let Some((que, si, no)) = INTERRUPTORES.iter().find(|(i, ..)| interruptor(v, i).is_some()) {
        return no.iter().map(|n| (format!("{que}=no"), n.to_string())).chain([(format!("{que}=si"), si.to_string())]).collect();
    }
    if c.iter().any(|x| x == CARGA_FONDO) {
        return fondos.iter().map(|f| (format!("modelo={f}"), f.rsplit('\\').next().unwrap_or(f).trim_end_matches(".safetensors").replace('_', " "))).collect();
    }
    Vec::new()
}

/// La clave sin la variante, y la variante.
pub fn partir(clave: &str) -> (&str, Option<(&str, &str)>) {
    match clave.rsplit_once('#').and_then(|(f, v)| Some((f, v.split_once('=')?))) {
        Some((f, v)) => (f, Some(v)),
        None => (clave, None),
    }
}

/// Deja el flujo, como lo guarda ComfyUI, con su variante y las veces que amplía. Dice si ha cambiado algo.
pub fn elegir(v: &mut Value, variante: Option<(&str, &str)>, aumento: Option<u32>) -> Result<bool> {
    let mut cambia = false;
    if let Some((que, valor)) = variante.filter(|x| x.0 != "modelo") {
        encender(v, que, valor == "si")?;
        cambia = true;
    }
    if let Some(a) = aumento.filter(|_| interruptor(v, POR_CUATRO).is_some()) {
        encender(v, POR_CUATRO, a == 4)?;
        cambia = true;
    }
    Ok(cambia)
}

/// Pone el modelo elegido y quita los interruptores con lo que no se usa, para no cargar ni pedir los modelos de la otra parte.
pub fn ajustar(g: &mut Grafo, variante: Option<(&str, &str)>) {
    if let Some((_, m)) = variante.filter(|x| x.0 == "modelo") {
        for n in g.values_mut().filter(|n| n["class_type"] == CARGA_FONDO) {
            n["inputs"]["bg_removal_name"] = m.into();
        }
    }
    let antes = g.clone();
    let destino = |v: &Value| {
        let mut v = v.clone();
        for _ in 0..antes.len() {
            let Some(n) = enlace(&v).and_then(|e| antes.get(e)).filter(|n| n["class_type"] == "ComfySwitchNode") else { break };
            let Some(si) = n["inputs"]["switch"].as_bool() else { break };
            v = n["inputs"][if si { "on_true" } else { "on_false" }].clone();
        }
        v
    };
    for v in g.values_mut().filter_map(|n| n["inputs"].as_object_mut()).flat_map(|i| i.values_mut()) {
        if enlace(v).is_some() {
            *v = destino(v);
        }
    }
    let Some(salida) = imagen_final(g) else { return };
    let mut suyos = Vec::new();
    arriba(g, enlace(&salida).unwrap_or_default(), &[], &mut suyos);
    let suyos: Vec<String> = suyos.into_iter().map(str::to_string).collect();
    // Con el nodo que la enseña, que es por donde se encuentra.
    g.retain(|id, n| suyos.contains(id) || n["inputs"]["images"] == salida);
}

pub struct Caso<'a> {
    pub imagen: &'a str,
    pub ancho: u32,
    pub alto: u32,
    pub aumento: u32,
}

/// El flujo con la imagen del caso. La semilla se queda como está: aquí no es para variar, y con otra hay modelos que fallan (RMBG 3.0
/// con la 1 repinta la foto en vez de sacar la silueta).
pub fn poner(f: &Flujo, caso: &Caso) -> Result<Grafo> {
    let salida = imagen_final(&f.g).context("no se sabe cuál es la imagen que da el flujo")?;
    let ultimo = enlace(&salida).unwrap_or_default();
    let mut suyos = Vec::new();
    arriba(&f.g, ultimo, &[], &mut suyos);
    let mut n: Grafo = f.g.iter().filter(|(k, _)| suyos.contains(&k.as_str())).map(|(k, v)| (k.clone(), v.clone())).collect();
    let [carga] = &cargas(&n, ultimo)[..] else { bail!("no se sabe qué imagen usa ese flujo") };
    ensure!(n[carga]["inputs"]["image"].is_string(), "no se sabe qué imagen usa ese flujo");
    n[carga]["inputs"]["image"] = caso.imagen.into();
    let megas = f64::from(caso.ancho) * f64::from(caso.alto) * f64::from(caso.aumento.pow(2)) / 1_048_576.0;
    for i in n.values_mut().filter_map(|x| x["inputs"].as_object_mut()) {
        for (k, v) in i.iter_mut().filter(|(_, v)| v.is_number()) {
            if caso.aumento > 0 && k.ends_with("megapixels") {
                *v = json!((megas * 100.0).round() / 100.0);
            }
        }
    }
    n.insert(SALIDA.into(), json!({ "class_type": "PreviewImage", "inputs": { "images": salida } }));
    Ok(n)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn guardado() -> Value {
        json!({ "nodes": [{ "type": "LoadImage", "inputs": [], "widgets_values": ["a.png", "image"] }, { "type": "x", "inputs": [{ "name": "extension", "widget": { "name": "extension" } }, { "name": "image" }, { "name": "SeedVR2", "widget": { "name": "SeedVR2" } }, { "name": "4x", "widget": { "name": "4x" } }], "widgets_values": ["jpg", false, true], "widgets_values_named": { "SeedVR2": false } }] })
    }

    #[test]
    fn enciende_lo_que_se_pide() {
        let mut v = guardado();
        assert_eq!(de(&v, &[], &[]), [("SeedVR2=no".into(), "Steppe".into()), ("SeedVR2=si".into(), "SeedVR2".into())]);
        assert!(elegir(&mut v, Some(("SeedVR2", "si")), Some(2)).unwrap());
        assert_eq!(v["nodes"][1]["widgets_values"], json!(["jpg", true, false]));
        assert_eq!(v["nodes"][1]["widgets_values_named"]["SeedVR2"], true);
        assert!(elegir(&mut v, Some(("RMBG 3.0", "si")), None).is_err());
        assert!(!elegir(&mut json!({ "nodes": [] }), None, Some(2)).unwrap());
        assert_eq!(partir(r"flujo:Utilities\Upscale.json#SeedVR2=si"), (r"flujo:Utilities\Upscale.json", Some(("SeedVR2", "si"))));
        assert_eq!(partir("flujo:C#.json"), ("flujo:C#.json", None));
    }

    #[test]
    fn un_modelo_de_cada_archivo() {
        let c = ["LoadBackgroundRemovalModel".to_string()];
        assert_eq!(de(&json!({}), &c, &[r"BiRefNet\birefnet_v2.safetensors".into()]), [(r"modelo=BiRefNet\birefnet_v2.safetensors".into(), "birefnet v2".into())]);
    }

    #[test]
    fn se_queda_solo_con_lo_suyo() {
        let mut g: Grafo = json!({
            "1": { "class_type": "LoadImage", "inputs": { "image": "del-usuario.png" } },
            "2": { "class_type": "Steppe", "inputs": { "imagen": ["1", 0], "seed": 0 } },
            "3": { "class_type": "SeedVR2LoadDiTModel", "inputs": { "model": "grande.safetensors" } },
            "4": { "class_type": "SeedVR2VideoUpscaler", "inputs": { "image": ["1", 0], "dit": ["3", 0], "seed": 7 } },
            "5": { "class_type": "ComfySwitchNode", "inputs": { "switch": false, "on_false": ["2", 0], "on_true": ["4", 0] } },
            "6": { "class_type": "PreviewImage", "inputs": { "images": ["5", 0] } },
            "7": { "class_type": "Image Saver Simple", "inputs": { "images": ["5", 0] } },
        })
        .as_object()
        .unwrap()
        .clone();
        ajustar(&mut g, None);
        assert!(!g.contains_key("3") && !g.contains_key("4") && !g.contains_key("5"));
        let f = Flujo { g, libres: vec![] };
        let n = poner(&f, &Caso { imagen: "k/a.png", ancho: 1024, alto: 512, aumento: 2 }).unwrap();
        assert_eq!((&n["1"]["inputs"]["image"], &n["2"]["inputs"]["seed"], n.len()), (&json!("k/a.png"), &json!(0), 3));
        assert_eq!(n[SALIDA]["inputs"]["images"], json!(["2", 0]));
    }

    #[test]
    fn cuales_valen() {
        let c = |l: &[&str]| l.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let m = |nombre: &str, l: &[&str], t, a| motivo(nombre, &json!({}), &c(l), t, a);
        assert_eq!(m("Remove Background", &["LoadImage", "X"], Tipo::Fondo, 0), None);
        assert!(m("I2I", &["LoadImage", "X"], Tipo::Fondo, 0).is_some() && m("I2I", &["LoadImage", "X"], Tipo::Ampliar, 2).is_some());
        assert!(m("T2I (Steppe 4x)", &["SteppeUpscaleLatent"], Tipo::Ampliar, 2).is_some());
        assert_eq!(m("I2I (Upscale)", &["LoadImage", "ResizeImageMaskNode"], Tipo::Ampliar, 2), None);
        assert!(m("I2I (Upscale)", &["LoadImage", "ResizeImageMaskNode"], Tipo::Ampliar, 4).is_some());
        assert_eq!(motivo("Upscale", &guardado(), &c(&["LoadImage", "SteppeUpscaleLatent"]), Tipo::Ampliar, 4), None);
    }
}
