//! Las pruebas de imagen, de edición, de vídeo, de quitar el fondo y de ampliar: los flujos que ya hay en ComfyUI, cambiando solo el
//! prompt, la semilla, el tamaño y las imágenes de las que parten.
//!
//! ComfyUI guarda los flujos como se ven en pantalla, pero para lanzarlos pide otro formato. Los convierte su propia web,
//! en una ventana que no se ve: el nodo `workflow-to-api-converter-endpoint` se equivoca con los subgrafos (en Flux 3 pone
//! otro muestreador; en LTX, 25 pistas de audio en vez de una). Lo convertido se guarda hasta que cambie el flujo o ComfyUI.
//!
//! De la pantalla del usuario no se toca nada: la ventana entra por `localhost` y no por `127.0.0.1`, así que no comparte
//! lo que la web recuerda. Lo que el flujo guardaba en la carpeta de salida no se guarda: la imagen va a los resultados.

mod variantes;
mod video;

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use anyhow::{Context, Result, anyhow, bail, ensure};
use serde_json::{Map, Value, json};
use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindowBuilder};

use super::{Carpetas, Modelo, Prueba, Respuesta, Tipo};
use crate::{App, gpu};

const FLUJOS: &str = r"ComfyUI\user\default\workflows";
/// Donde se le dejan las imágenes de las que parte una prueba, dentro de su carpeta de entrada. Al acabar se borra.
const ENTRADA: &str = "k-lab-sandbox";
/// La misma imagen con otro nombre: para repetir un caso que no lleva semilla, o ComfyUI devuelve lo que ya tiene.
const OTRA: &str = "otra-";
/// Donde deja los vídeos: en su carpeta de salida, que es de donde él deja recogerlos. También se borra.
const SALIDAS: &str = r"ComfyUI\output\k-lab-sandbox";
/// Lo que puede tardar una imagen.
const ESPERA_IMAGEN: Duration = Duration::from_secs(1800);

/// Un flujo en el formato que se lanza: nodo → `{ class_type, inputs }`.
type Grafo = Map<String, Value>;

// ---------- Qué flujos hay ----------

fn comfyui(app: &App) -> Option<PathBuf> {
    app.manifiestos().into_iter().find(|p| p.id == "comfyui").map(|p| p.carpeta(&app.raiz))
}

fn carpeta(app: &App) -> Option<PathBuf> {
    comfyui(app).map(|c| c.join(FLUJOS))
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

/// Los que por dentro son como los de editar pero piden algo más que una instrucción, por lo que dice su nombre.
const ESPECIALES: [(&str, &str); 8] = [
    ("mask", "necesita una máscara"),
    ("bounding box", "necesita recuadros marcados sobre la imagen"),
    ("local", "necesita zonas señaladas sobre la imagen"),
    ("upscale", "amplía la imagen, no la edita"),
    ("remove background", "quita el fondo, no sigue una instrucción"),
    ("outpainting", "amplía el encuadre, no sigue una instrucción"),
    ("subject extraction", "recorta un objeto, no edita la imagen"),
    ("layer decomposition", "separa la imagen en capas"),
];

/// Los que cargan un modelo de la carpeta de modelos.
const CARGADORES: [&str; 5] = ["UNETLoader", "CLIPLoader", "VAELoader", "LoraLoaderModelOnly", "CheckpointLoaderSimple"];

/// Los modelos que piden los nodos de fuera de los subgrafos. Los de dentro pueden venir cambiados desde fuera: de esos se
/// encarga `falta`, con el flujo ya convertido.
fn modelos_de(v: &Value) -> Vec<String> {
    let de_fuera = v["nodes"].as_array().into_iter().flatten().filter(|n| !matches!(n["mode"].as_u64(), Some(2 | 4)) && n["type"].as_str().is_some_and(|t| CARGADORES.contains(&t)));
    de_fuera.filter_map(|n| n["widgets_values"][0].as_str()).filter(|m| m.ends_with(".safetensors")).map(str::to_string).collect()
}

/// Por qué no se puede usar un flujo en las pruebas de un tipo; nada, si se puede. `imagenes`: las que lleva cada caso.
fn motivo(nombre: &str, v: &Value, tipo: Tipo, imagenes: usize, aumento: u32, hay: &dyn Fn(&str) -> bool) -> Option<String> {
    let c = clases(v);
    let tiene = |x: &str| c.iter().any(|y| y.contains(x));
    let cargas: Vec<&String> = c.iter().filter(|x| x.contains("Load") && ["Image", "Video", "Audio", "Mask"].iter().any(|y| x.contains(y))).collect();
    let nombre = nombre.to_lowercase();
    let especial = ESPECIALES.iter().find(|(n, _)| nombre.contains(n)).map(|(_, m)| *m);
    let m = if c.is_empty() {
        "no es un flujo de los que guarda la pantalla de ComfyUI"
    } else if tipo == Tipo::Video {
        match video::motivo(&c, &titulos(v), imagenes) {
            Some(m) => m,
            None => return sin_modelo(v, hay),
        }
    } else if ["SaveVideo", "CreateVideo", "VideoCombine", "MiniMaxH3"].iter().any(|x| tiene(x)) {
        "hace vídeo"
    } else if !c.iter().any(|x| da_imagen(x)) {
        "no enseña ni guarda ninguna imagen"
    } else if variantes::sin_instruccion(tipo) {
        match variantes::motivo(&nombre, v, &c, tipo, aumento) {
            Some(m) => m,
            None => return sin_modelo(v, hay),
        }
    } else if tipo == Tipo::Edicion && cargas.is_empty() {
        "no parte de ninguna imagen"
    } else if tipo == Tipo::Imagen && !cargas.is_empty() {
        "parte de una imagen, no solo de un prompt"
    } else if let Some(m) = especial.filter(|_| tipo == Tipo::Edicion) {
        m
    } else if !tiene("TextEncode") && !tiene("PrimitiveStringMultiline") {
        "no lleva prompt"
    } else if tipo == Tipo::Imagen && !c.iter().any(|x| es_lienzo(x)) {
        "no se sabe dónde va el tamaño"
    } else if cargas.iter().any(|x| *x != "LoadImage") {
        "carga algo más que imágenes"
    } else if tipo == Tipo::Edicion && cargas.len() == 1 && imagenes > 1 {
        "solo admite una imagen"
    } else {
        return sin_modelo(v, hay);
    };
    Some(m.into())
}

fn sin_modelo(v: &Value, hay: &dyn Fn(&str) -> bool) -> Option<String> {
    modelos_de(v).into_iter().find(|m| !hay(m)).map(|m| format!("falta el modelo {}", m.rsplit('\\').next().unwrap_or(&m)))
}

/// Los títulos de los nodos, también los de los subgrafos.
fn titulos(v: &Value) -> Vec<String> {
    let de_dentro = v["definitions"]["subgraphs"].as_array().into_iter().flatten().flat_map(|s| s["nodes"].as_array().into_iter().flatten());
    v["nodes"].as_array().into_iter().flatten().chain(de_dentro).filter_map(|n| n["title"].as_str().map(str::to_string)).collect()
}

fn da_imagen(clase: &str) -> bool {
    clase == "PreviewImage" || clase.contains("SaveImage") || clase.starts_with("Image Saver")
}

fn es_lienzo(clase: &str) -> bool {
    clase.contains("Empty") && clase.contains("Latent")
}

/// Las carpetas de los modelos, una por tipo.
fn de_modelos(app: &App) -> Vec<PathBuf> {
    std::fs::read_dir(app.raiz.raiz.join(r"Modelos\Imagen\ComfyUI")).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect()
}

/// Los modelos de una carpeta, con la subcarpeta delante, como los nombra ComfyUI.
fn archivos_de(raiz: &Path) -> Vec<String> {
    let mut v = Vec::new();
    let mut pila = vec![raiz.to_path_buf()];
    while let Some(d) = pila.pop() {
        for f in std::fs::read_dir(&d).into_iter().flatten().flatten().map(|e| e.path()) {
            if f.is_dir() {
                pila.push(f);
            } else if f.extension().is_some_and(|e| e == "safetensors") {
                v.extend(f.strip_prefix(raiz).ok().map(|r| r.display().to_string()));
            }
        }
    }
    v.sort();
    v
}

/// Todos los flujos: primero los que se pueden usar; los demás, con su motivo.
pub fn modelos(app: &App, tipo: Tipo, imagenes: usize, aumento: u32) -> Vec<Modelo> {
    let Some(raiz) = carpeta(app) else { return vec![] };
    let tipos = de_modelos(app);
    let hay = |m: &str| tipos.iter().any(|t| t.join(m).is_file());
    let fondos = if tipo == Tipo::Fondo { archivos_de(&app.raiz.raiz.join(r"Modelos\Imagen\ComfyUI\background_removal")) } else { vec![] };
    let mut v = Vec::new();
    let mut pila = vec![raiz.clone()];
    while let Some(d) = pila.pop() {
        for f in std::fs::read_dir(&d).into_iter().flatten().flatten().map(|e| e.path()) {
            if f.is_dir() {
                pila.push(f);
            } else if let Some(r) = f.strip_prefix(&raiz).ok().filter(|_| f.extension().is_some_and(|e| e == "json")) {
                let nombre = r.with_extension("").display().to_string().replace('\\', " · ");
                let flujo = std::fs::read(&f).ok().and_then(|b| serde_json::from_slice::<Value>(&b).ok());
                let motivo = match &flujo {
                    Some(flujo) => motivo(&nombre, flujo, tipo, imagenes, aumento, &hay),
                    None => Some("el archivo no se entiende".into()),
                };
                let uno = |clave: String, nombre: String, motivo: Option<String>| Modelo { clave, nombre, variante: None, bytes: None, motivo, donde: None, va_en: Vec::new(), voces: Vec::new(), pide_idioma: false };
                let clave = format!("flujo:{}", r.display());
                let suyas = flujo.filter(|_| motivo.is_none() && variantes::sin_instruccion(tipo)).map(|f| variantes::de(&f, &clases(&f), &fondos)).unwrap_or_default();
                if suyas.is_empty() {
                    v.push(uno(clave, nombre, motivo));
                } else {
                    v.extend(suyas.into_iter().map(|(x, n)| uno(format!("{clave}#{x}"), n, None)));
                }
            }
        }
    }
    v.sort_by_key(|m| (m.motivo.is_some(), m.nombre.to_lowercase()));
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
        let abierto = !klab_core::estado::puertos_en_escucha().contains(&puerto) && app.estado_de(&p).procesos.is_empty();
        if abierto {
            crate::ordenes::ejecutar(h, "accion", &json!({ "id": p.id, "que": "arrancar" })).map_err(anyhow::Error::msg)?;
        }
        let fin = Instant::now() + Duration::from_secs(180);
        while Instant::now() < fin {
            if c.leer("/system_stats").is_some() {
                if abierto {
                    crate::reposo::apuntar(&app, &p);
                }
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
        let tipos = de_modelos(app);
        let nombrados: HashSet<&str> = g.values().filter_map(|n| n["inputs"].as_object()).flat_map(|i| i.values()).filter_map(Value::as_str).filter(|s| [".safetensors", ".gguf", ".sft", ".pth", ".ckpt"].iter().any(|e| s.ends_with(e))).collect();
        for f in nombrados.iter().flat_map(|n| tipos.iter().map(move |t| t.join(n))).filter(|f| f.is_file()) {
            super::pasar::enfriar(&f);
        }
    }

    /// Genera una imagen o un vídeo: lo que ha tardado, el archivo y su extensión.
    fn generar(&self, g: &Grafo, sigue: &dyn Fn() -> bool) -> Result<(f64, Vec<u8>, &'static str)> {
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
        ensure!(!dato("filename").is_empty(), "el flujo no ha dado ningún resultado");
        let video = g[SALIDA]["class_type"] == "SaveVideo";
        ensure!(!video || dato("filename").ends_with(".mp4"), "el vídeo no ha salido en MP4");
        // Las imágenes, en WebP casi sin pérdida: un PNG de 4096 px ocupa más de 20 MB. Los vídeos, como salen.
        let mut r = super::pasar::agente()
            .get(self.url("/view"))
            .query("filename", dato("filename"))
            .query("subfolder", dato("subfolder"))
            .query("type", dato("type"))
            .query_pairs((!video).then_some(("preview", "webp;95")))
            .call()
            .context("no se ha podido recoger el resultado")?;
        ensure!(r.status().is_success(), "no se ha podido recoger el resultado");
        Ok((s, r.body_mut().with_config().limit(500 << 20).read_to_vec()?, if video { "mp4" } else { "webp" }))
    }
}

/// Por qué no acepta un flujo: lo del nodo que falla dice más que lo general.
fn por_que_no(v: &Value) -> String {
    let nodo = v["node_errors"].as_object().and_then(|n| n.values().next());
    let detalle = nodo.map(|n| format!("{}: {} {}", n["class_type"].as_str().unwrap_or_default(), n["errors"][0]["message"].as_str().unwrap_or_default(), n["errors"][0]["details"].as_str().unwrap_or_default()));
    detalle.or_else(|| v["error"]["message"].as_str().map(str::to_string)).unwrap_or_else(|| "ComfyUI no acepta el flujo".into()).chars().take(300).collect()
}

// ---------- Convertir ----------

/// Un flujo listo para lanzar.
pub struct Flujo {
    pub g: Grafo,
    /// Cómo se llaman las entradas de imagen que su nodo admite y el flujo no usa, en orden.
    libres: Vec<String>,
}

/// El flujo listo para lanzar, de los ya convertidos o recién convertido. `aumento`: las veces que amplía, en las de ampliar.
pub fn preparar(h: &AppHandle, c: &Comfy, modelo: &Modelo, aumento: Option<u32>, sigue: &dyn Fn() -> bool) -> Result<Flujo> {
    let app = h.state::<App>();
    let (clave, variante) = variantes::partir(&modelo.clave);
    let ruta = carpeta(&app).context("falta ComfyUI")?.join(clave.strip_prefix("flujo:").context("no es un flujo")?);
    let mut crudo = std::fs::read(&ruta).context("no existe ese flujo")?;
    let mut flujo: Value = serde_json::from_slice(&crudo).context("el flujo no se entiende")?;
    if variantes::elegir(&mut flujo, variante, aumento)? {
        crudo = serde_json::to_vec(&flujo)?;
    }
    let version = c.leer("/system_stats").map(|v| v["system"]["comfyui_version"].to_string()).unwrap_or_default();
    let suma = ring::digest::digest(&ring::digest::SHA256, &[crudo.as_slice(), version.as_bytes()].concat());
    let guardado = Carpetas::de(&app).flujos.join(format!("{}.json", suma.as_ref()[..8].iter().map(|b| format!("{b:02x}")).collect::<String>()));
    let mut g: Grafo = match std::fs::read(&guardado).ok().and_then(|b| serde_json::from_slice(&b).ok()) {
        Some(g) => g,
        None => {
            let g = convertir(h, c, &flujo, sigue)?;
            std::fs::create_dir_all(guardado.parent().unwrap_or(&guardado))?;
            klab_core::guardado::escribir(&guardado, &g)?;
            g
        }
    };
    let info = super::pasar::agente().get(c.url("/object_info")).call().context("ComfyUI no responde")?.body_mut().with_config().limit(200 << 20).read_json::<Value>()?;
    corregir(&mut g, &flujo, &info);
    if variante.is_some() || aumento.is_some() {
        variantes::ajustar(&mut g, variante);
    }
    if let Some((m, clase)) = falta(&g, &info) {
        bail!("falta un modelo: {m} ({clase})");
    }
    let libres = libres(&g, &info);
    Ok(Flujo { g, libres })
}

/// Un flujo del usuario en el formato que se lanza, para los programas que generan con él (K-Studio). `ruta`: desde la carpeta de
/// los flujos, con su extensión.
pub fn para_lanzar(h: &AppHandle, ruta: &str) -> Result<Grafo> {
    ensure!(de_dentro(ruta), "no es la ruta de un flujo");
    let c = Comfy::abrir(h)?;
    let modelo = Modelo { clave: format!("flujo:{ruta}"), nombre: String::new(), variante: None, bytes: None, motivo: None, donde: None, va_en: Vec::new(), voces: Vec::new(), pide_idioma: false };
    Ok(preparar(h, &c, &modelo, None, &|| true)?.g)
}

/// Si una ruta que viene de fuera se queda dentro de la carpeta y es de un flujo. Lo de detrás de `#` sería una variante.
fn de_dentro(ruta: &str) -> bool {
    let p = Path::new(ruta);
    !ruta.contains('#') && p.extension().is_some_and(|e| e == "json") && p.components().all(|c| matches!(c, std::path::Component::Normal(_)))
}

fn convertir(h: &AppHandle, c: &Comfy, flujo: &Value, sigue: &dyn Fn() -> bool) -> Result<Grafo> {
    const VENTANA: &str = "sandbox-comfyui";
    // De uno en uno: la ventana es la misma para una prueba que para un programa.
    static UNO: parking_lot::Mutex<()> = parking_lot::Mutex::new(());
    let _uno = UNO.lock();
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
        .filter(|(_, n)| n["class_type"].as_str().is_some_and(da_imagen))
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

/// El principio y el número de una entrada de imagen numerada: `images.image_2`, `image10`.
fn numerada(casilla: &str) -> Option<(&str, u32)> {
    let base = casilla.trim_end_matches(|c: char| c.is_ascii_digit());
    let acaba = base.trim_end_matches('_').ends_with("image");
    casilla[base.len()..].parse().ok().filter(|_| acaba).map(|n| (base, n))
}

/// Por dónde entran las imágenes cuando el flujo lleva varias: el nodo y sus entradas, de la primera a la última. Es lo que dice
/// cuál es la «imagen 1»; el orden de los nodos que las cargan no quiere decir nada.
fn entradas(g: &Grafo, salida: &str) -> Option<(String, Vec<String>)> {
    let mut v = Vec::new();
    arriba(g, salida, &[], &mut v);
    let de = |id: &str| {
        let mut l: Vec<(u32, String)> = g[id]["inputs"].as_object().into_iter().flatten().filter(|(_, x)| enlace(x).is_some_and(|e| !cargas(g, e).is_empty())).filter_map(|(k, _)| Some((numerada(k)?.1, k.clone()))).collect();
        l.sort();
        l.into_iter().map(|x| x.1).collect::<Vec<_>>()
    };
    v.into_iter().map(|id| (id.to_string(), de(id))).filter(|(_, l)| !l.is_empty()).max_by_key(|(_, l)| l.len())
}

/// Los nodos que cargan una imagen por encima de otro, él incluido.
fn cargas(g: &Grafo, desde: &str) -> Vec<String> {
    let mut v = Vec::new();
    arriba(g, desde, &[], &mut v);
    v.into_iter().filter(|i| g[*i]["class_type"] == "LoadImage").map(str::to_string).collect()
}

/// Las entradas de imagen que quedan libres en ese nodo, según lo que ComfyUI dice de su clase.
fn libres(g: &Grafo, info: &Value) -> Vec<String> {
    let Some((nodo, usadas)) = imagen_final(g).and_then(|s| entradas(g, enlace(&s)?)) else { return vec![] };
    let Some((base, ultima)) = usadas.last().and_then(|u| numerada(u)) else { return vec![] };
    let i = &info[g[&nodo]["class_type"].as_str().unwrap_or_default()]["input"];
    // Sueltas (`image3`), o de las que crecen solas (`images.image_3`), con su lista de nombres.
    let (grupo, suelta) = base.split_once('.').unwrap_or(("", base));
    let nombres = ["required", "optional"].iter().find_map(|k| i[k][grupo][1]["template"]["names"].as_array());
    (ultima + 1..ultima + 100)
        .take_while(|n| {
            let n = format!("{suelta}{n}");
            nombres.map_or_else(|| ["required", "optional"].iter().any(|k| !i[k][&n].is_null()), |l| l.iter().any(|x| *x == n.as_str()))
        })
        .map(|n| format!("{base}{n}"))
        .collect()
}

/// Cambia las imágenes del flujo por las del caso. Si el caso trae menos, las entradas que sobran se quitan; si trae más, se
/// añaden haciendo con ellas lo mismo que el flujo hace con la última.
fn poner_imagenes(g: &mut Grafo, libres: &[String], salida: &str, imagenes: &[String]) -> Result<()> {
    let todas = cargas(g, salida);
    ensure!(!todas.is_empty(), "el flujo no usa ninguna imagen");
    if let [una] = &todas[..] {
        ensure!(imagenes.len() == 1, "ese flujo solo admite una imagen");
        g[una]["inputs"]["image"] = imagenes[0].as_str().into();
        return Ok(());
    }
    let (nodo, usadas) = entradas(g, salida).filter(|(_, l)| l.len() > 1).context("no se sabe en qué orden van las imágenes de ese flujo")?;
    let ultima = g[&nodo]["inputs"][usadas.last().context("sin entradas")?].clone();
    for (i, x) in imagenes.iter().enumerate() {
        if let Some(casilla) = usadas.get(i) {
            let desde = enlace(&g[&nodo]["inputs"][casilla]).unwrap_or_default().to_string();
            let [carga] = &cargas(g, &desde)[..] else { bail!("no se sabe en qué orden van las imágenes de ese flujo") };
            g[carga]["inputs"]["image"] = x.as_str().into();
            continue;
        }
        let casilla = libres.get(i - usadas.len()).with_context(|| format!("ese flujo no admite más de {} imágenes", usadas.len() + libres.len()))?;
        let desde = enlace(&ultima).unwrap_or_default();
        let mut cadena = Vec::new();
        arriba(g, desde, &[], &mut cadena);
        // Los nodos por los que pasa la imagen; lo demás (modelos, medidas) se comparte.
        let cadena: Vec<String> = cadena.into_iter().filter(|n| !cargas(g, n).is_empty()).map(str::to_string).collect();
        let otro = |n: &str| format!("{SALIDA}-{i}-{n}");
        for n in &cadena {
            let mut copia = g[n].clone();
            for v in copia["inputs"].as_object_mut().into_iter().flat_map(|o| o.values_mut()) {
                if let Some(e) = enlace(v).filter(|e| cadena.iter().any(|c| c == e)).map(&otro) {
                    v[0] = e.into();
                }
            }
            if copia["class_type"] == "LoadImage" {
                copia["inputs"]["image"] = x.as_str().into();
            }
            g.insert(otro(n), copia);
        }
        g[&nodo]["inputs"][casilla] = json!([otro(desde), ultima[1]]);
    }
    for casilla in usadas.iter().skip(imagenes.len()) {
        g[&nodo]["inputs"].as_object_mut().context("sin entradas")?.remove(casilla);
    }
    Ok(())
}

/// Lo que se pone en un flujo para cada caso.
struct Caso<'a> {
    prompt: &'a str,
    semilla: u64,
    ancho: u32,
    alto: u32,
    /// Como las nombra `LoadImage`. Vacío en las de texto a imagen.
    imagenes: &'a [String],
}

/// El flujo con el prompt, la semilla, el tamaño y las imágenes puestos, y solo la imagen final como salida.
fn poner(f: &Flujo, caso: &Caso) -> Result<Grafo> {
    let mut g = f.g.clone();
    let salida = imagen_final(&g).context("no se sabe cuál es la imagen que da el flujo")?;
    let ultimo = enlace(&salida).unwrap_or_default().to_string();
    let (nodo, casilla) = casilla_del_prompt(&g, &ultimo).context("no se sabe dónde va el prompt en ese flujo")?;
    if !caso.imagenes.is_empty() {
        poner_imagenes(&mut g, &f.libres, &ultimo, caso.imagenes)?;
    }
    let mut suyos = Vec::new();
    arriba(&g, &ultimo, &[], &mut suyos);
    // Solo lo que hace falta para la imagen: fuera lo que guardaba o enseñaba otras cosas.
    let mut n: Grafo = g.iter().filter(|(k, _)| suyos.contains(&k.as_str())).map(|(k, v)| (k.clone(), v.clone())).collect();
    n[&nodo]["inputs"][&casilla] = caso.prompt.into();
    // Que no se cuele una de las que el flujo tenía guardadas.
    let ajena = n.values().any(|x| x["class_type"] == "LoadImage" && !caso.imagenes.iter().any(|i| x["inputs"]["image"] == i.as_str()));
    ensure!(!ajena, "el flujo usa una imagen que K-Lab no sabe cambiar");

    let lienzo = n.values().find(|x| x["class_type"].as_str().is_some_and(es_lienzo) && !x["inputs"]["width"].is_null()).map(|x| x["inputs"].clone());
    // Al editar, muchos sacan el tamaño de la propia imagen: entonces no hay nada que poner.
    let lienzo = match lienzo {
        None if caso.imagenes.is_empty() => bail!("no se sabe dónde va el tamaño en ese flujo"),
        Some(l) if enlace(&l["width"]).is_some_and(|e| !cargas(&n, e).is_empty()) => None,
        l => l,
    };
    let (ancho, alto) = (caso.ancho, caso.alto);
    for x in n.values_mut() {
        let Some(i) = x["inputs"].as_object_mut() else { continue };
        for (k, v) in i.iter_mut() {
            for (medida, valor) in [("width", ancho), ("height", alto)] {
                // Si el tamaño viene de otro nodo, en todos los sitios a los que lo lleva; si está escrito, en las casillas que se
                // llaman igual y tienen lo mismo.
                let de_alli = lienzo.as_ref().is_some_and(|l| *v == l[medida]) && (enlace(v).is_some() || k == medida);
                if de_alli {
                    *v = valor.into();
                    break;
                }
            }
            if matches!(k.as_str(), "seed" | "noise_seed") && v.is_number() {
                *v = caso.semilla.into();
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

/// Lo que una prueba deja en las carpetas de ComfyUI mientras dura.
#[derive(Default)]
struct Entrada {
    carpetas: Vec<PathBuf>,
    archivos: Vec<PathBuf>,
    /// Si hay que limpiar lo que deja el Extender de MiniMax.
    comfyui: Option<PathBuf>,
}

impl Entrada {
    fn poner(app: &App, p: &Prueba) -> Result<Entrada> {
        let (comfyui, c) = (comfyui(app).context("falta ComfyUI")?, Carpetas::de(app));
        let mut e = Entrada::default();
        if p.tipo == Tipo::Video {
            // Lo que dejara una prueba que se cortó de golpe.
            video::limpiar(&comfyui);
            e.carpetas.push(comfyui.join(SALIDAS));
            e.comfyui = Some(comfyui.clone());
        }
        if p.imagenes() == 0 {
            return Ok(e);
        }
        let d = comfyui.join(r"ComfyUI\input").join(ENTRADA);
        std::fs::create_dir_all(&d)?;
        e.carpetas.push(d.clone());
        for i in p.textos.iter().flat_map(|t| &t.imagenes) {
            let b = std::fs::read(c.imagen(i)?)?;
            std::fs::write(d.join(i), &b).context("no se ha podido dar la imagen a ComfyUI")?;
            if variantes::sin_instruccion(p.tipo) {
                std::fs::write(d.join(format!("{OTRA}{i}")), &b)?;
            }
            if p.tipo == Tipo::Video {
                e.archivos.extend(video::dejar_imagen(&comfyui, &super::huella_de(&b, 32), &b)?);
            }
        }
        Ok(e)
    }
}

impl Drop for Entrada {
    fn drop(&mut self) {
        for d in &self.carpetas {
            let _ = std::fs::remove_dir_all(d);
        }
        for f in &self.archivos {
            let _ = std::fs::remove_file(f);
        }
        if let Some(c) = &self.comfyui {
            video::limpiar(c);
        }
    }
}

/// El flujo con cada caso puesto. Falla si alguno no se puede poner: se sabe antes de pedir la gráfica.
pub fn montar(app: &App, f: &Flujo, p: &Prueba) -> Result<Vec<Grafo>> {
    p.textos.iter().map(|t| montado(app, f, p, t, u64::from(p.ajustes.semilla), false)).collect()
}

/// `otra`: para volver a hacer el mismo caso.
fn montado(app: &App, f: &Flujo, p: &Prueba, t: &super::Texto, semilla: u64, otra: bool) -> Result<Grafo> {
    let (ancho, alto) = match (p.imagen, t.imagenes.first()) {
        (Some(t), _) => (t.ancho, t.alto),
        // El flujo que no saca el tamaño de la imagen lleva el de la primera, de 32 en 32.
        (None, Some(i)) => {
            let (a, b) = super::medidas_png(&std::fs::read(Carpetas::de(app).imagen(i)?)?).context("una imagen de la prueba no se entiende")?;
            (a / 32 * 32, b / 32 * 32)
        }
        (None, None) => bail!("la prueba no es de imagen"),
    };
    if variantes::sin_instruccion(p.tipo) {
        let imagen = &format!("{ENTRADA}/{}{}", if otra { OTRA } else { "" }, t.imagenes.first().context("hay un caso sin imagen")?);
        return variantes::poner(f, &variantes::Caso { imagen, ancho, alto, aumento: p.aumento.unwrap_or(0) });
    }
    let imagenes: Vec<String> = t.imagenes.iter().map(|i| format!("{ENTRADA}/{i}")).collect();
    let prompt = &p.prompt.replace(super::HUECO, &t.texto);
    if p.tipo == Tipo::Video {
        let c = Carpetas::de(app);
        let huellas = t.imagenes.iter().map(|i| Ok(super::huella_de(&std::fs::read(c.imagen(i)?)?, 32))).collect::<Result<Vec<_>>>()?;
        let imagenes: Vec<_> = imagenes.into_iter().zip(huellas).collect();
        let salida = &comfyui(app).context("falta ComfyUI")?.join(SALIDAS);
        return video::poner(f, &video::Caso { prompt, semilla, ancho, alto, segundos: p.segundos.context("falta la duración")?, imagenes: &imagenes, salida });
    }
    poner(f, &Caso { prompt, semilla, ancho, alto, imagenes: &imagenes })
}

/// Todos los casos con un flujo. Las imágenes van a `destino`.
pub fn pasar(app: &App, c: &Comfy, f: &Flujo, p: &Prueba, destino: &Path, sigue: &dyn Fn() -> bool, hechos: &dyn Fn(usize)) -> Result<Hecho> {
    let _entrada = Entrada::poner(app, p)?;
    std::fs::create_dir_all(destino)?;
    let mut respuestas = Vec::new();
    for (n, g) in montar(app, f, p)?.iter().enumerate() {
        let r = c.generar(g, sigue);
        ensure!(sigue(), "parado");
        respuestas.push(match r {
            Ok((s, b, extension)) => {
                let suma = ring::digest::digest(&ring::digest::SHA256, &b);
                let f = format!("{n}-{}.{extension}", suma.as_ref()[..6].iter().map(|b| format!("{b:02x}")).collect::<String>());
                std::fs::write(destino.join(&f), b).context("no se ha podido guardar el resultado")?;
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
    let caliente_s = if otras.is_empty() { c.generar(&montado(app, f, p, &p.textos[0], u64::from(p.ajustes.semilla) + 1, true)?, sigue)?.0 } else { otras.iter().sum::<f64>() / otras.len() as f64 };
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
        let n = poner(&Flujo { g: ejemplo(), libres: vec![] }, &Caso { prompt: "un gato", semilla: 7, ancho: 768, alto: 512, imagenes: &[] }).unwrap();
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

    /// Como los de varias imágenes: dos cargas (la primera no es la del número más bajo), cada una con su escala.
    fn de_varias() -> Flujo {
        let g = grafo(json!({
            "9": { "class_type": "SaveImage", "inputs": { "images": ["8", 0] } },
            "8": { "class_type": "VAEDecode", "inputs": { "samples": ["3", 0] } },
            "3": { "class_type": "KSampler", "inputs": { "seed": 5, "positive": ["6", 0], "latent_image": ["5", 0] } },
            "5": { "class_type": "EmptyLatentImage", "inputs": { "width": ["60", 0], "height": ["60", 1] } },
            "60": { "class_type": "ResolutionSelector", "inputs": { "megapixels": 2 } },
            "6": { "class_type": "TextEncodeVarias", "inputs": { "prompt": "", "images.image_1": ["20", 0], "images.image_2": ["21", 0] } },
            "20": { "class_type": "Escala", "inputs": { "image": ["31", 0] } },
            "21": { "class_type": "Escala", "inputs": { "image": ["30", 0] } },
            "30": { "class_type": "LoadImage", "inputs": { "image": "del usuario.png" } },
            "31": { "class_type": "LoadImage", "inputs": { "image": "otra suya.png" } },
        }));
        let info = json!({ "TextEncodeVarias": { "input": { "required": { "images": ["COMFY_AUTOGROW_V3", { "template": { "names": ["image_1", "image_2", "image_3"] } }] } } } });
        let libres = libres(&g, &info);
        Flujo { g, libres }
    }

    fn con(f: &Flujo, imagenes: &[&str]) -> Result<Grafo> {
        let imagenes: Vec<String> = imagenes.iter().map(|i| i.to_string()).collect();
        poner(f, &Caso { prompt: "un gato", semilla: 7, ancho: 768, alto: 512, imagenes: &imagenes })
    }

    /// La imagen que llega a una entrada del nodo 6.
    fn llega<'a>(n: &'a Grafo, casilla: &str) -> &'a Value {
        let c = cargas(n, enlace(&n["6"]["inputs"][casilla]).unwrap());
        assert_eq!(c.len(), 1);
        &n[&c[0]]["inputs"]["image"]
    }

    #[test]
    fn pone_las_imagenes_en_su_orden() {
        let f = de_varias();
        assert_eq!(f.libres, ["images.image_3"]);
        let n = con(&f, &["a", "b"]).unwrap();
        assert_eq!((llega(&n, "images.image_1"), llega(&n, "images.image_2")), (&json!("a"), &json!("b")));
        // El tamaño no salía de la imagen: se le pone.
        assert_eq!((&n["5"]["inputs"]["width"], &n["5"]["inputs"]["height"]), (&json!(768), &json!(512)));
        // Una de menos: su entrada desaparece, y lo que colgaba de ella.
        let n = con(&f, &["a"]).unwrap();
        assert!(n["6"]["inputs"].get("images.image_2").is_none() && !n.contains_key("30") && !n.contains_key("21"));
        // Una de más: pasa por lo mismo que la última, sin tocar a las otras.
        let n = con(&f, &["a", "b", "c"]).unwrap();
        assert_eq!((llega(&n, "images.image_2"), llega(&n, "images.image_3")), (&json!("b"), &json!("c")));
        assert_eq!(n[enlace(&n["6"]["inputs"]["images.image_3"]).unwrap()]["class_type"], "Escala");
        assert!(con(&f, &["a", "b", "c", "d"]).is_err());
    }

    #[test]
    fn edita_una_imagen() {
        let mut f = de_varias();
        f.g["6"]["inputs"].as_object_mut().unwrap().remove("images.image_2");
        f.g["5"]["inputs"] = json!({ "width": ["91", 0], "height": ["91", 1] });
        f.g.insert("91".into(), json!({ "class_type": "GetImageSize", "inputs": { "image": ["20", 0] } }));
        let n = con(&f, &["a"]).unwrap();
        assert_eq!(llega(&n, "images.image_1"), "a");
        // Saca el tamaño de la imagen: se deja.
        assert_eq!(n["5"]["inputs"]["width"], json!(["91", 0]));
        assert!(con(&f, &["a", "b"]).is_err());
    }

    #[test]
    fn rutas_de_fuera() {
        assert!(de_dentro(r"Flux 2\T2I (Steppe 4x).json") && de_dentro("Flux 2/T2I.json"));
        for malo in [r"..\x.json", r"C:\x.json", r"\x.json", "Flux 2/../../x.json", "Flux 2/T2I.txt", "Flux 2/T2I.json#SeedVR2=si", ""] {
            assert!(!de_dentro(malo), "{malo}");
        }
    }

    #[test]
    fn por_que_no_vale_un_flujo() {
        let f = |l: &[&str]| json!({ "nodes": [{ "type": "x" }], "definitions": { "subgraphs": [{ "nodes": l.iter().map(|t| json!({ "type": t })).collect::<Vec<_>>() }] } });
        let m = |nombre: &str, l: &[&str], tipo, imagenes| motivo(nombre, &f(l), tipo, imagenes, 0, &|_| true);
        let (t2i, i2i) = (["EmptyLatentImage", "SaveImage", "CLIPTextEncode"], ["LoadImage", "SaveImage", "TextEncodeQwen"]);
        assert_eq!(m("T2I", &t2i, Tipo::Imagen, 1), None);
        assert_eq!(m("I2I", &i2i, Tipo::Edicion, 1), None);
        assert!(m("T2I", &t2i, Tipo::Edicion, 1).is_some() && m("I2I", &i2i, Tipo::Imagen, 1).is_some());
        assert_eq!(m("I2I", &i2i, Tipo::Edicion, 2).unwrap(), "solo admite una imagen");
        assert_eq!(m("I2I (Multi)", &["LoadImage", "LoadImage", "SaveImage", "TextEncodeQwen"], Tipo::Edicion, 5), None);
        assert_eq!(m("I2I (Mask)", &i2i, Tipo::Edicion, 1).unwrap(), "necesita una máscara");
        assert_eq!(m("T2V", &["EmptyLTXVLatentVideo", "SaveVideo"], Tipo::Imagen, 1).unwrap(), "hace vídeo");
        // Con el prompt en una caja y un codificador de otro nombre; y un nodo que se llama «Video» pero amplía imágenes.
        assert_eq!(m("I2I (Multi)", &["LoadImage", "LoadImage", "SaveImage", "PainterFluxImageEdit", "PrimitiveStringMultiline"], Tipo::Edicion, 2), None);
        assert_eq!(m("Upscale", &["LoadImage", "SaveImage", "SeedVR2VideoUpscaler"], Tipo::Edicion, 1).unwrap(), "amplía la imagen, no la edita");
        // Los apagados no cuentan, y el modelo que no está se dice.
        let v = json!({ "nodes": [{ "type": "EmptyLatentImage" }, { "type": "SaveImage" }, { "type": "CLIPTextEncode" }, { "type": "LoadImage", "mode": 4 }, { "type": "VAELoader", "widgets_values": ["Flux\\v.safetensors"] }] });
        assert_eq!(motivo("T2I", &v, Tipo::Imagen, 1, 0, &|_| true), None);
        assert_eq!(motivo("T2I", &v, Tipo::Imagen, 1, 0, &|_| false).unwrap(), "falta el modelo v.safetensors");
        assert!(motivo("x", &json!({ "3": { "class_type": "KSampler" } }), Tipo::Imagen, 1, 0, &|_| true).is_some());
    }
}
