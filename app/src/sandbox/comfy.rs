//! Las pruebas de imagen: los flujos que ya hay en ComfyUI, cambiando solo el prompt, la semilla y el tamaño.
//!
//! ComfyUI guarda los flujos como se ven en pantalla, pero para lanzarlos pide otro formato. Los convierte su propia web,
//! en una ventana que no se ve: el nodo `workflow-to-api-converter-endpoint` se equivoca con los subgrafos (en Flux 3 pone
//! otro muestreador; en LTX, 25 pistas de audio en vez de una). Lo convertido se guarda hasta que cambie el flujo o ComfyUI.
//!
//! De la pantalla del usuario no se toca nada: la ventana entra por `localhost` y no por `127.0.0.1`, así que no comparte
//! lo que la web recuerda. Lo que el flujo guardaba en la carpeta de salida no se guarda: la imagen va a los resultados.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use anyhow::{Context, Result, anyhow, bail, ensure};
use serde_json::{Map, Value, json};
use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindowBuilder};

use super::{Carpetas, Modelo, Prueba, Respuesta};
use crate::{App, act_modelos::escribir, gpu};

const FLUJOS: &str = r"ComfyUI\user\default\workflows";
/// Lo que puede tardar una imagen.
const ESPERA_IMAGEN: Duration = Duration::from_secs(1800);

/// Un flujo en el formato que se lanza: nodo → `{ class_type, inputs }`.
type Grafo = Map<String, Value>;

// ---------- Qué flujos hay ----------

fn carpeta(app: &App) -> Option<PathBuf> {
    app.manifiestos().into_iter().find(|p| p.id == "comfyui").map(|p| p.carpeta(&app.raiz).join(FLUJOS))
}

/// Las clases de los nodos de un flujo, también las de sus subgrafos. Los apagados no cuentan.
fn clases(v: &Value) -> Vec<String> {
    let de = |l: &Value| l.as_array().into_iter().flatten().filter(|n| !matches!(n["mode"].as_u64(), Some(2 | 4))).filter_map(|n| n["type"].as_str().map(str::to_string)).collect::<Vec<_>>();
    let mut c = de(&v["nodes"]);
    for s in v["definitions"]["subgraphs"].as_array().into_iter().flatten() {
        c.extend(de(&s["nodes"]));
    }
    c
}

/// Un flujo que hace una imagen solo con un prompt.
fn de_texto_a_imagen(v: &Value) -> bool {
    let c = clases(v);
    let carga = |x: &String| x.contains("Load") && ["Image", "Video", "Audio", "Mask"].iter().any(|y| x.contains(y));
    c.iter().any(|x| x == "PreviewImage" || x.contains("SaveImage") || x.starts_with("Image Saver")) && c.iter().any(|x| x.contains("Empty") && x.contains("Latent")) && !c.iter().any(|x| carga(x) || x.contains("Video"))
}

pub fn modelos(app: &App) -> Vec<Modelo> {
    let Some(raiz) = carpeta(app) else { return vec![] };
    let mut v = Vec::new();
    let mut pila = vec![raiz.clone()];
    while let Some(d) = pila.pop() {
        for f in std::fs::read_dir(&d).into_iter().flatten().flatten().map(|e| e.path()) {
            if f.is_dir() {
                pila.push(f);
            } else if f.extension().is_some_and(|e| e == "json") {
                let Some(flujo) = std::fs::read(&f).ok().and_then(|b| serde_json::from_slice::<Value>(&b).ok()) else { continue };
                if let Some(r) = f.strip_prefix(&raiz).ok().filter(|_| de_texto_a_imagen(&flujo)) {
                    v.push(Modelo { clave: format!("flujo:{}", r.display()), nombre: r.with_extension("").display().to_string().replace('\\', " · "), variante: None, bytes: None });
                }
            }
        }
    }
    v.sort_by_key(|m| m.nombre.to_lowercase());
    v
}

// ---------- Hablar con ComfyUI ----------

pub struct Comfy {
    puerto: u16,
}

impl Comfy {
    /// El que está abierto o, si no, se abre.
    pub fn abrir(h: &AppHandle) -> Result<Comfy> {
        let app = h.state::<App>();
        let p = app.manifiestos().into_iter().find(|p| p.id == "comfyui").context("falta ComfyUI")?;
        let puerto = app.puerto_comfyui().context("no se sabe en qué puerto escucha ComfyUI")?;
        let c = Comfy { puerto };
        if c.leer("/system_stats").is_some() {
            return Ok(c);
        }
        ensure!(app.trabajos.de(&p.id).is_none_or(|t| t.fin.is_some()), "ComfyUI se está actualizando");
        if !klab_core::estado::puertos_en_escucha().contains(&puerto) && app.estado_de(&p).procesos.is_empty() {
            crate::ordenes::ejecutar(h, "accion", &json!({ "id": p.id, "que": "arrancar" })).map_err(anyhow::Error::msg)?;
        }
        let fin = Instant::now() + Duration::from_secs(180);
        while Instant::now() < fin {
            if c.leer("/system_stats").is_some() {
                return Ok(c);
            }
            std::thread::sleep(Duration::from_millis(300));
        }
        bail!("ComfyUI no ha arrancado: mira su consola")
    }

    fn url(&self, ruta: &str) -> String {
        format!("http://127.0.0.1:{}{ruta}", self.puerto)
    }

    fn leer(&self, ruta: &str) -> Option<Value> {
        gpu::leer_de(&self.url(ruta))
    }

    pub fn pid(&self) -> Option<u32> {
        klab_core::red::pid_que_escucha(self.puerto)
    }

    /// Deja lo que esté haciendo el Sandbox y suelta la memoria.
    pub fn parar(&self) {
        let _ = gpu::enviar_a(&self.url("/interrupt"), Some(json!({})));
        self.soltar();
    }

    fn soltar(&self) {
        let _ = gpu::enviar_a(&self.url("/free"), Some(json!({ "unload_models": true, "free_memory": true })));
    }

    /// Espera a que no haya nada en su cola: lo que esté generando el usuario va primero.
    pub fn esperar_libre(&self, sigue: &dyn Fn() -> bool, avisar: &dyn Fn()) -> Result<()> {
        loop {
            let q = self.leer("/queue").context("ComfyUI no responde")?;
            if ["queue_running", "queue_pending"].iter().all(|k| q[k].as_array().is_none_or(Vec::is_empty)) {
                return Ok(());
            }
            avisar();
            ensure!(sigue(), "parado");
            std::thread::sleep(Duration::from_millis(500));
        }
    }

    /// Sin ningún modelo cargado, ni en la gráfica ni en la RAM ni en la caché de Windows.
    pub fn enfriar(&self, app: &App, g: &Grafo) {
        self.soltar();
        let fin = Instant::now() + Duration::from_secs(20);
        while Instant::now() < fin && self.leer("/system_stats").is_some_and(|v| v["devices"][0]["torch_vram_total"].as_f64().unwrap_or(0.0) > 64.0 * 1_048_576.0) {
            std::thread::sleep(Duration::from_millis(100));
        }
        let raiz = app.raiz.raiz.join(r"Modelos\Imagen\ComfyUI");
        let tipos: Vec<PathBuf> = std::fs::read_dir(&raiz).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect();
        let nombrados: HashSet<&str> = g.values().filter_map(|n| n["inputs"].as_object()).flat_map(|i| i.values()).filter_map(Value::as_str).filter(|s| [".safetensors", ".gguf", ".sft", ".pth", ".ckpt"].iter().any(|e| s.ends_with(e))).collect();
        for f in nombrados.iter().flat_map(|n| tipos.iter().map(move |t| t.join(n))).filter(|f| f.is_file()) {
            super::pasar::enfriar(&f);
        }
    }

    /// Genera una imagen: lo que ha tardado y la imagen.
    fn generar(&self, g: &Grafo, sigue: &dyn Fn() -> bool) -> Result<(f64, Vec<u8>)> {
        let desde = Instant::now();
        let v: Value = super::pasar::agente().post(self.url("/prompt")).send_json(json!({ "prompt": g, "client_id": "k-lab-sandbox" })).context("ComfyUI no responde")?.body_mut().read_json().context("ComfyUI ha respondido algo raro")?;
        let Some(id) = v["prompt_id"].as_str() else { bail!("{}", por_que_no(&v)) };
        let h = loop {
            ensure!(sigue(), "parado");
            ensure!(desde.elapsed() < ESPERA_IMAGEN, "ha tardado demasiado");
            if let Some(h) = self.leer(&format!("/history/{id}")).and_then(|mut h| h.get_mut(id).map(Value::take)) {
                break h;
            }
            std::thread::sleep(Duration::from_millis(50));
        };
        let total = desde.elapsed().as_secs_f64();
        let pasos = || h["status"]["messages"].as_array().into_iter().flatten();
        if h["status"]["status_str"] != "success" {
            let e = pasos().find(|m| m[0] == "execution_error").map(|m| m[1].clone()).unwrap_or_default();
            bail!("{}: {}", e["node_type"].as_str().unwrap_or("ComfyUI"), e["exception_message"].as_str().unwrap_or("se ha interrumpido").trim());
        }
        // Lo que dice ComfyUI es más exacto que preguntarle cada poco.
        let cuando = |que: &str| pasos().find(|m| m[0] == que).and_then(|m| m[1]["timestamp"].as_f64());
        let s = cuando("execution_start").zip(cuando("execution_success")).map_or(total, |(a, b)| (b - a) / 1000.0);
        let i = &h["outputs"][SALIDA]["images"][0];
        let dato = |k: &str| i[k].as_str().unwrap_or_default().to_string();
        ensure!(!dato("filename").is_empty(), "el flujo no ha dado ninguna imagen");
        // En WebP casi sin pérdida: un PNG de 4096 px ocupa más de 20 MB.
        let mut r = super::pasar::agente()
            .get(self.url("/view"))
            .query("filename", dato("filename"))
            .query("subfolder", dato("subfolder"))
            .query("type", dato("type"))
            .query("preview", "webp;95")
            .call()
            .context("no se ha podido recoger la imagen")?;
        ensure!(r.status().is_success(), "no se ha podido recoger la imagen");
        Ok((s, r.body_mut().with_config().limit(200 << 20).read_to_vec()?))
    }
}

/// Por qué no acepta un flujo: lo del nodo que falla dice más que lo general.
fn por_que_no(v: &Value) -> String {
    let nodo = v["node_errors"].as_object().and_then(|n| n.values().next());
    let detalle = nodo.map(|n| format!("{}: {} {}", n["class_type"].as_str().unwrap_or_default(), n["errors"][0]["message"].as_str().unwrap_or_default(), n["errors"][0]["details"].as_str().unwrap_or_default()));
    detalle.or_else(|| v["error"]["message"].as_str().map(str::to_string)).unwrap_or_else(|| "ComfyUI no acepta el flujo".into()).chars().take(300).collect()
}

// ---------- Convertir ----------

/// El flujo listo para lanzar, de los ya convertidos o recién convertido.
pub fn preparar(h: &AppHandle, c: &Comfy, modelo: &Modelo, sigue: &dyn Fn() -> bool) -> Result<Grafo> {
    let app = h.state::<App>();
    let ruta = carpeta(&app).context("falta ComfyUI")?.join(modelo.clave.strip_prefix("flujo:").context("no es un flujo")?);
    let crudo = std::fs::read(&ruta).context("no existe ese flujo")?;
    let version = c.leer("/system_stats").map(|v| v["system"]["comfyui_version"].to_string()).unwrap_or_default();
    let suma = ring::digest::digest(&ring::digest::SHA256, &[crudo.as_slice(), version.as_bytes()].concat());
    let guardado = Carpetas::de(&app).flujos.join(format!("{}.json", suma.as_ref()[..8].iter().map(|b| format!("{b:02x}")).collect::<String>()));
    let flujo: Value = serde_json::from_slice(&crudo).context("el flujo no se entiende")?;
    let mut g: Grafo = match std::fs::read(&guardado).ok().and_then(|b| serde_json::from_slice(&b).ok()) {
        Some(g) => g,
        None => {
            let g = convertir(h, c, &flujo, sigue)?;
            std::fs::create_dir_all(guardado.parent().unwrap_or(&guardado))?;
            escribir(&guardado, &g)?;
            g
        }
    };
    let info = super::pasar::agente().get(c.url("/object_info")).call().context("ComfyUI no responde")?.body_mut().with_config().limit(200 << 20).read_json::<Value>()?;
    corregir(&mut g, &flujo, &info);
    if let Some((m, clase)) = falta(&g, &info) {
        bail!("falta un modelo: {m} ({clase})");
    }
    Ok(g)
}

fn convertir(h: &AppHandle, c: &Comfy, flujo: &Value, sigue: &dyn Fn() -> bool) -> Result<Grafo> {
    const VENTANA: &str = "sandbox-comfyui";
    if let Some(v) = h.get_webview_window(VENTANA) {
        let _ = v.destroy();
    }
    let url = format!("http://localhost:{}/", c.puerto).parse()?;
    let v = WebviewWindowBuilder::new(h, VENTANA, WebviewUrl::External(url))
        .title("K-Lab: ComfyUI")
        .inner_size(1200.0, 800.0)
        .visible(false)
        .focused(false)
        .skip_taskbar(true)
        .additional_browser_args(crate::BROWSER_ARGS)
        .build()
        .context("no se ha podido abrir la web de ComfyUI")?;
    struct Cerrar(tauri::WebviewWindow);
    impl Drop for Cerrar {
        fn drop(&mut self) {
            let _ = self.0.destroy();
        }
    }
    let v = Cerrar(v);
    let preguntar = |js: &str| -> Option<String> {
        let (tx, rx) = std::sync::mpsc::channel();
        v.0.eval_with_callback(js, move |r| drop(tx.send(r))).ok()?;
        serde_json::from_str::<Option<String>>(&rx.recv_timeout(Duration::from_secs(20)).ok()?).ok()?
    };
    let esperar = |js: &str, que: &str, s: u64| -> Result<String> {
        let fin = Instant::now() + Duration::from_secs(s);
        while Instant::now() < fin {
            ensure!(sigue(), "parado");
            if let Some(r) = preguntar(js).filter(|r| !r.is_empty()) {
                return Ok(r);
            }
            std::thread::sleep(Duration::from_millis(200));
        }
        bail!("{que}")
    };
    esperar("(window.app && app.graph && app.extensionManager && window.LiteGraph && Object.keys(LiteGraph.registered_node_types).length > 100) ? 'si' : ''", "la web de ComfyUI no termina de cargar", 120)?;
    // Se deja un momento después de cargarlo: algunos nodos rellenan sus casillas al aparecer.
    let js = format!(
        "(async () => {{ const z = (ms) => new Promise((r) => setTimeout(r, ms)); try {{ await z(1500); await app.loadGraphData({flujo}); await z(1000); window.__klab = JSON.stringify({{ bien: (await app.graphToPrompt()).output }}); }} catch (e) {{ window.__klab = JSON.stringify({{ mal: String(e) }}); }} }})()"
    );
    v.0.eval(js).context("no se ha podido convertir el flujo")?;
    let r: Value = serde_json::from_str(&esperar("window.__klab || ''", "la web de ComfyUI no termina de convertir el flujo", 60)?)?;
    match r["bien"].as_object().filter(|g| !g.is_empty()) {
        Some(g) => Ok(g.clone()),
        None => bail!("la web de ComfyUI no ha podido convertir el flujo: {}", r["mal"].as_str().unwrap_or("ha salido vacío")),
    }
}

/// Lo que se puede elegir en una casilla de lista.
fn opciones<'a>(info: &'a Value, clase: &str, casilla: &str) -> Option<Vec<&'a str>> {
    let e = ["required", "optional"].iter().map(|k| &info[clase]["input"][k][casilla]).find(|e| e.is_array())?;
    let l = if e[0].is_array() { &e[0] } else { &e[1]["options"] };
    Some(l.as_array()?.iter().filter_map(Value::as_str).collect())
}

/// La web cambia un modelo por el que venía en la plantilla original si el flujo aún lo nombra, aunque no esté en el disco. Se
/// vuelve a poner el que el usuario había elegido.
fn corregir(g: &mut Grafo, flujo: &Value, info: &Value) {
    let nodo = |id: &str| {
        let ultimo = id.rsplit(':').next().unwrap_or(id).to_string();
        let todos = flujo["nodes"].as_array().into_iter().flatten().chain(flujo["definitions"]["subgraphs"].as_array().into_iter().flatten().flat_map(|s| s["nodes"].as_array().into_iter().flatten()));
        todos.filter(|n| n["id"].to_string().trim_matches('"') == ultimo).cloned().collect::<Vec<_>>()
    };
    for (id, n) in g.iter_mut() {
        let clase = n["class_type"].as_str().unwrap_or_default().to_string();
        let Some(inputs) = n["inputs"].as_object_mut() else { continue };
        for (k, v) in inputs.iter_mut() {
            let (Some(x), Some(o)) = (v.as_str(), opciones(info, &clase, k)) else { continue };
            if o.is_empty() || o.contains(&x) {
                continue;
            }
            let elegido = nodo(id).iter().filter(|m| m["type"] == clase.as_str()).flat_map(|m| m["widgets_values"].as_array().cloned().unwrap_or_default()).find(|w| w.as_str().is_some_and(|w| o.contains(&w)));
            if let Some(e) = elegido {
                *v = e;
            }
        }
    }
}

/// Un modelo que nombra el flujo y no está, con el nodo que lo pide: para decirlo claro antes de cargar nada.
fn falta(g: &Grafo, info: &Value) -> Option<(String, String)> {
    g.values().find_map(|n| {
        let clase = n["class_type"].as_str()?;
        n["inputs"].as_object()?.iter().find_map(|(k, v)| {
            let (x, o) = (v.as_str()?, opciones(info, clase, k)?);
            (x.contains(".safetensors") && !o.contains(&x)).then(|| (x.to_string(), clase.to_string()))
        })
    })
}

// ---------- Las casillas ----------

/// El nodo que se añade para recoger la imagen.
const SALIDA: &str = "klab";

/// El nodo al que apunta un enlace (`["12", 0]`); si es un valor, nada.
fn enlace(v: &Value) -> Option<&str> {
    let l = v.as_array().filter(|l| l.len() == 2 && l[1].is_u64())?;
    l[0].as_str()
}

/// Lo que hay por encima de un nodo, él incluido, sin pasar por las entradas de `sin`.
fn arriba<'a>(g: &'a Grafo, desde: &'a str, sin: &[&str], v: &mut Vec<&'a str>) {
    if v.contains(&desde) || !g.contains_key(desde) {
        return;
    }
    v.push(desde);
    for (_, x) in g[desde]["inputs"].as_object().into_iter().flatten().filter(|(k, _)| !sin.contains(&k.as_str())) {
        if let Some(e) = enlace(x) {
            arriba(g, e, sin, v);
        }
    }
}

/// La imagen que enseña el flujo: la de fuera de los subgrafos o, si no hay, la primera.
fn imagen_final(g: &Grafo) -> Option<Value> {
    let mut l: Vec<(&String, &Value)> = g
        .iter()
        .filter(|(_, n)| n["class_type"].as_str().is_some_and(|c| c == "PreviewImage" || c.contains("SaveImage") || c.starts_with("Image Saver")))
        .map(|(id, n)| (id, &n["inputs"]["images"]))
        .filter(|(_, v)| enlace(v).is_some())
        .collect();
    l.sort_by_key(|(id, _)| id.contains(':'));
    l.first().map(|x| x.1.clone())
}

/// La casilla del prompt: nodo y entrada.
fn casilla_del_prompt(g: &Grafo, salida: &str) -> Option<(String, String)> {
    let mut v = Vec::new();
    arriba(g, salida, &["negative", "model", "vae", "clip"], &mut v);
    let textos = |clase: &dyn Fn(&str) -> bool, casilla: &str| {
        v.iter().filter(|i| g[**i]["class_type"].as_str().is_some_and(clase) && g[**i]["inputs"][casilla].is_string()).map(|i| (i.to_string(), casilla.to_string())).collect::<Vec<_>>()
    };
    // Una caja de texto grande que acaba en el prompt o, si no hay, el propio codificador.
    for l in [textos(&|c| c == "PrimitiveStringMultiline", "value"), textos(&|c| c.contains("TextEncode"), "text"), textos(&|c| c.contains("TextEncode"), "prompt")] {
        match l.len() {
            0 => {}
            1 => return l.into_iter().next(),
            _ => return l.into_iter().find(|(i, _)| g[i]["_meta"]["title"].as_str().is_some_and(|t| t.to_lowercase().contains("prompt") && !t.to_lowercase().contains("negative"))),
        }
    }
    None
}

/// El flujo con el prompt, la semilla y el tamaño puestos, y solo la imagen final como salida.
fn poner(g: &Grafo, prompt: &str, semilla: u64, ancho: u32, alto: u32) -> Result<Grafo> {
    let salida = imagen_final(g).context("no se sabe cuál es la imagen que da el flujo")?;
    let ultimo = enlace(&salida).unwrap_or_default().to_string();
    let (nodo, casilla) = casilla_del_prompt(g, &ultimo).context("no se sabe dónde va el prompt en ese flujo")?;
    let mut suyos = Vec::new();
    arriba(g, &ultimo, &[], &mut suyos);
    // Solo lo que hace falta para la imagen: fuera lo que guardaba o enseñaba otras cosas.
    let mut n: Grafo = g.iter().filter(|(k, _)| suyos.contains(&k.as_str())).map(|(k, v)| (k.clone(), v.clone())).collect();
    n[&nodo]["inputs"][&casilla] = prompt.into();

    let lienzo = n.iter().find(|(_, x)| x["class_type"].as_str().is_some_and(|c| c.contains("Empty") && c.contains("Latent")) && !x["inputs"]["width"].is_null()).map(|(_, x)| x["inputs"].clone()).context("no se sabe dónde va el tamaño en ese flujo")?;
    for x in n.values_mut() {
        let Some(i) = x["inputs"].as_object_mut() else { continue };
        for (k, v) in i.iter_mut() {
            for (medida, valor) in [("width", ancho), ("height", alto)] {
                // Si el tamaño viene de otro nodo, en todos los sitios a los que lo lleva; si está escrito, en las casillas que se
                // llaman igual y tienen lo mismo.
                let de_alli = *v == lienzo[medida] && (enlace(v).is_some() || k == medida);
                if de_alli {
                    *v = valor.into();
                    break;
                }
            }
            if matches!(k.as_str(), "seed" | "noise_seed") && v.is_number() {
                *v = semilla.into();
            }
        }
    }
    n.insert(SALIDA.into(), json!({ "class_type": "PreviewImage", "inputs": { "images": salida } }));
    Ok(n)
}

// ---------- Pasar la prueba ----------

pub struct Hecho {
    pub frio_s: f64,
    pub caliente_s: f64,
    pub respuestas: Vec<Respuesta>,
}

/// Todos los prompts con un flujo. Las imágenes van a `destino`.
pub fn pasar(c: &Comfy, g: &Grafo, p: &Prueba, destino: &Path, sigue: &dyn Fn() -> bool, hechos: &dyn Fn(usize)) -> Result<Hecho> {
    let t = p.imagen.context("la prueba no es de imagen")?;
    let semilla = u64::from(p.ajustes.semilla);
    let con = |texto: &str, semilla| poner(g, &p.prompt.replace(super::HUECO, texto), semilla, t.ancho, t.alto);
    std::fs::create_dir_all(destino)?;
    let mut respuestas = Vec::new();
    for (n, x) in p.textos.iter().enumerate() {
        let r = con(&x.texto, semilla).and_then(|g| c.generar(&g, sigue));
        ensure!(sigue(), "parado");
        respuestas.push(match r {
            Ok((s, b)) => {
                let suma = ring::digest::digest(&ring::digest::SHA256, &b);
                let f = format!("{n}-{}.webp", suma.as_ref()[..6].iter().map(|b| format!("{b:02x}")).collect::<String>());
                std::fs::write(destino.join(&f), b).context("no se ha podido guardar la imagen")?;
                Respuesta { total_s: s, archivo: Some(f), ..Default::default() }
            }
            Err(e) => Respuesta { error: Some(format!("{e:#}")), ..Default::default() },
        });
        hechos(n + 1);
        // Si falla la primera, fallarán todas: mejor saberlo ya.
        if let (0, Some(e)) = (n, &respuestas[0].error) {
            return Err(anyhow!("{e}"));
        }
    }
    let frio_s = respuestas[0].total_s;
    // Ya cargado: la media de las demás. Con un solo prompt, otra vez con otra semilla, o ComfyUI devuelve la que ya tiene.
    let otras: Vec<f64> = respuestas[1..].iter().filter(|r| r.error.is_none()).map(|r| r.total_s).collect();
    let caliente_s = if otras.is_empty() { c.generar(&con(&p.textos[0].texto, semilla + 1)?, sigue)?.0 } else { otras.iter().sum::<f64>() / otras.len() as f64 };
    Ok(Hecho { frio_s, caliente_s, respuestas })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn grafo(v: Value) -> Grafo {
        v.as_object().unwrap().clone()
    }

    /// Como los de verdad: el prompt en una caja, el tamaño en otro nodo, dos salidas y el negativo aparte.
    fn ejemplo() -> Grafo {
        grafo(json!({
            "9": { "class_type": "PreviewImage", "inputs": { "images": ["1:8", 0] } },
            "1:52": { "class_type": "Image Saver Simple", "inputs": { "images": ["1:8", 0], "path": "" } },
            "1:8": { "class_type": "VAEDecode", "inputs": { "samples": ["1:3", 0], "vae": ["1:12", 0] } },
            "1:12": { "class_type": "VAELoader", "inputs": { "vae_name": "v.safetensors" } },
            "1:3": { "class_type": "KSampler", "inputs": { "seed": 5, "positive": ["1:6", 0], "negative": ["1:7", 0], "latent_image": ["1:5", 0] } },
            "1:6": { "class_type": "CLIPTextEncode", "inputs": { "text": ["1:19", 0] }, "_meta": { "title": "Text" } },
            "1:7": { "class_type": "CLIPTextEncode", "inputs": { "text": "feo" } },
            "1:19": { "class_type": "PrimitiveStringMultiline", "inputs": { "value": "" } },
            "1:5": { "class_type": "EmptyLatentImage", "inputs": { "width": ["2", 0], "height": ["2", 1], "batch_size": 1 } },
            "1:4": { "class_type": "Flux2Scheduler", "inputs": { "width": ["2", 0], "height": 1024 } },
            "2": { "class_type": "SetImageSize", "inputs": { "width": 1024, "height": 1024 } },
        }))
    }

    #[test]
    fn pone_prompt_semilla_y_tamano() {
        let n = poner(&ejemplo(), "un gato", 7, 768, 512).unwrap();
        assert_eq!(n["1:19"]["inputs"]["value"], "un gato");
        assert_eq!(n["1:7"]["inputs"]["text"], "feo");
        assert_eq!(n["1:3"]["inputs"]["seed"], 7);
        assert_eq!((&n["1:5"]["inputs"]["width"], &n["1:5"]["inputs"]["height"], &n["1:5"]["inputs"]["batch_size"]), (&json!(768), &json!(512), &json!(1)));
        // Solo lo que hace falta, y una sola salida.
        assert!(!n.contains_key("1:52") && !n.contains_key("9") && !n.contains_key("1:4"));
        assert_eq!(n[SALIDA]["inputs"]["images"], json!(["1:8", 0]));
    }

    #[test]
    fn el_prompt_en_el_codificador() {
        let mut g = ejemplo();
        g.remove("1:19");
        g["1:6"]["inputs"]["text"] = "de antes".into();
        assert_eq!(casilla_del_prompt(&g, "1:8"), Some(("1:6".into(), "text".into())));
    }

    #[test]
    fn vuelve_al_modelo_elegido() {
        let mut g = grafo(json!({ "38": { "class_type": "CLIPLoader", "inputs": { "clip_name": "original.safetensors", "type": "qwen" } } }));
        let flujo = json!({ "nodes": [{ "id": 38, "type": "CLIPLoader", "widgets_values": ["Q\\mio.safetensors", "qwen"] }] });
        let info = json!({ "CLIPLoader": { "input": { "required": { "clip_name": [["Q\\mio.safetensors", "otro.safetensors"]], "type": ["COMBO", { "options": ["qwen"] }] } } } });
        corregir(&mut g, &flujo, &info);
        assert_eq!(g["38"]["inputs"]["clip_name"], "Q\\mio.safetensors");
    }

    #[test]
    fn solo_los_de_texto_a_imagen() {
        let f = |l: &[&str]| json!({ "nodes": [{ "type": "x" }], "definitions": { "subgraphs": [{ "nodes": l.iter().map(|t| json!({ "type": t })).collect::<Vec<_>>() }] } });
        assert!(de_texto_a_imagen(&f(&["EmptyLatentImage", "SaveImage"])));
        assert!(!de_texto_a_imagen(&f(&["EmptyLatentImage", "SaveImage", "LoadImage"])));
        assert!(!de_texto_a_imagen(&f(&["EmptyLTXVLatentVideo", "SaveVideo"])));
    }
}
