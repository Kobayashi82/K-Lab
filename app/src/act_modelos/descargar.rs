//! Descargar un modelo nuevo a partir de su enlace de Hugging Face o de Civitai: primero se enseña qué hay y cuánto ocupa
//! cada variante; luego se baja lo elegido a su sitio dentro de `Modelos` y queda apuntado de dónde salió.
//!
//! Solo se bajan pesos y archivos de configuración. El código que traen algunos repos, no. Una descarga a medias se
//! guarda, también si se cierra K-Lab, hasta que se sigue o se quita.

use super::apuntar::{Enlace, civitai, entender, origen_civitai, origen_hf};
use super::*;

const PESOS: &[&str] = &["gguf", "safetensors", "onnx", "pt", "pth", "ckpt", "bin"];
/// Los que pueden llevar código dentro, que se ejecuta al cargarlos.
const CON_CODIGO: &[&str] = &["pt", "pth", "ckpt", "bin"];
const CONFIGURACION: &[&str] = &["json", "txt", "jinja", "model", "tiktoken", "yaml", "yml"];
/// Por debajo no son pesos.
const MINIMO: u64 = 1_000_000;
const MAX_VERSIONES: usize = 30;

/// Algo que se puede elegir: un archivo de pesos con sus trozos.
#[derive(Clone, Debug, Serialize)]
struct Opcion {
    /// Lo que se manda al elegirla.
    clave: String,
    nombre: String,
    detalle: String,
    bytes: u64,
    variante: Option<String>,
    /// Ya está en este PC, aquí.
    tengo: Option<String>,
    aviso: Option<String>,
    /// Lo que se ha pedido con el enlace.
    elegida: bool,
    #[serde(skip)]
    archivos: Vec<Pieza>,
    #[serde(skip)]
    origen: Origen,
}

/// Un archivo, dónde está y cómo se llama.
#[derive(Clone, Debug, Serialize, Deserialize)]
struct Pieza {
    url: String,
    /// De quién es la clave que hace falta.
    cuenta: String,
    /// `local`, vacío hasta que se elige el sitio.
    archivo: Archivo,
}

struct Pagina {
    titulo: String,
    url: String,
    /// Hay que haber aceptado sus condiciones y aún no se puede entrar.
    cerrada: bool,
    opciones: Vec<Opcion>,
    /// De Hugging Face: los de configuración, por si el programa los necesita al lado.
    configuracion: Vec<Pieza>,
    codigo: Vec<String>,
    base: String,
    carpeta: String,
}

/// Una descarga sin acabar.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub(super) struct Descarga {
    pub nombre: String,
    pub url: String,
    pub bytes: u64,
    destino: PathBuf,
    piezas: Vec<Pieza>,
    origenes: Origenes,
    /// La ha parado el usuario: no sigue hasta que lo diga.
    #[serde(default)]
    pub parada: bool,
}

/// Lo que pide la interfaz.
#[derive(Deserialize)]
pub struct Pedido {
    enlace: String,
    claves: Vec<String>,
    base: String,
    carpeta: String,
    /// Otro nombre para el archivo, si es uno solo.
    #[serde(default)]
    nombre: Option<String>,
    #[serde(default)]
    configuracion: bool,
}

fn extension(n: &str) -> String {
    Path::new(n).extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default()
}

fn ultimo(ruta: &str) -> &str {
    ruta.rsplit('/').next().unwrap_or(ruta)
}

/// Si vale como nombre de carpeta o de archivo en Windows, sin salirse de donde está.
fn vale(n: &str) -> bool {
    let reservado = ["con", "prn", "aux", "nul"].contains(&n.split('.').next().unwrap_or("").to_lowercase().as_str());
    !n.is_empty() && n.len() <= 150 && !reservado && n.trim() == n && !n.starts_with('.') && !n.ends_with('.') && !n.chars().any(|c| c.is_control() || "\\/:*?\"<>|".contains(c))
}

/// Las carpetas de `Modelos` donde se puede poner algo: las categorías y las de ComfyUI.
fn bases(modelos: &Path) -> Vec<String> {
    let mut v: Vec<String> = ["Texto", "Voz", "Audio", "Imagen"].map(String::from).into();
    let mut c: Vec<String> = std::fs::read_dir(modelos.join("Imagen").join("ComfyUI")).into_iter().flatten().flatten().filter(|e| e.path().is_dir()).map(|e| format!("Imagen\\ComfyUI\\{}", e.file_name().to_string_lossy())).collect();
    c.sort_by_key(|x| x.to_lowercase());
    v.extend(c);
    v
}

/// Dónde va, según lo que dice su página.
fn sugerir_base(rutas: &[&str], tarea: &str, tipo: &str, hay: &[String]) -> String {
    const CARPETAS: &[(&str, &str)] = &[("lora", "loras"), ("text_encoder", "text_encoders"), ("latent_upscale", "latent_upscale_models"), ("upscale", "upscale_models"), ("controlnet", "controlnet"), ("diffusion_model", "diffusion_models"), ("vae", "vae"), ("checkpoint", "checkpoints"), ("embedding", "embeddings"), ("textualinversion", "embeddings")];
    let comfy = |c: &str| Some(format!("Imagen\\ComfyUI\\{c}")).filter(|b| hay.contains(b));
    let t = format!("{} {}", tipo.to_lowercase(), rutas.first().map(|r| r.to_lowercase()).unwrap_or_default());
    let de_lenguaje = ["text-generation", "translation", "image-text-to-text", "any-to-any", "feature-extraction", "sentence-similarity"].contains(&tarea);
    if !de_lenguaje && let Some(b) = CARPETAS.iter().find(|(x, _)| t.contains(x) && !(*x == "embedding" && t.ends_with(".gguf"))).and_then(|(_, c)| comfy(c)) {
        return b;
    }
    match tarea {
        "text-to-speech" | "automatic-speech-recognition" => "Voz".into(),
        "text-to-audio" | "audio-to-audio" => "Audio".into(),
        t if t.ends_with("-to-image") || t.ends_with("-to-video") || t == "image-segmentation" => comfy("diffusion_models").unwrap_or_else(|| "Imagen".into()),
        _ => "Texto".into(),
    }
}

/// La variante, si el nombre la dice.
fn variante(n: &str) -> Option<String> {
    klab_core::modelos::variante(n.rsplit_once('.').map_or(n, |x| x.0))
}

fn pieza_hf(repo: &str, commit: &str, ruta: &str, r: &Remoto) -> Pieza {
    Pieza {
        url: url_hf(repo, commit, ruta),
        cuenta: cuentas::HF.into(),
        archivo: Archivo { remoto: ruta.into(), local: PathBuf::new(), bytes: r.bytes, sha256: r.sha256.clone(), oid: r.oid.clone() },
    }
}

/// Los archivos de pesos de un repo, con sus trozos y sus datos juntos.
fn opciones_hf(repo: &str, commit: &str, a: &Arbol, pedido: Option<&str>) -> Vec<Opcion> {
    let mut grupos: BTreeMap<String, Vec<(&String, &Remoto)>> = BTreeMap::new();
    for (k, r) in a {
        // `x.onnx.data` y `x.onnx_data` van con `x.onnx`.
        let principal = k.strip_suffix(".data").or_else(|| k.strip_suffix("_data")).filter(|p| p.ends_with(".onnx") && a.contains_key(*p)).unwrap_or(k);
        if !PESOS.contains(&extension(principal).as_str()) {
            continue;
        }
        let clave = TROZO.captures(principal).map_or_else(|| principal.to_string(), |c| format!("{}{}", &c[1], &c[3]));
        grupos.entry(clave).or_default().push((k, r));
    }
    grupos
        .into_iter()
        .filter(|(_, l)| l.iter().map(|x| x.1.bytes).sum::<u64>() >= MINIMO)
        .map(|(clave, l)| {
            let n = ultimo(&clave).to_string();
            let trozos = l.iter().filter(|x| TROZO.is_match(x.0)).count();
            let carpeta = clave.rsplit_once('/').map_or("", |x| x.0);
            let detalle = [carpeta.to_string(), if trozos > 1 { format!("{trozos} partes") } else { String::new() }].into_iter().filter(|x| !x.is_empty()).collect::<Vec<_>>().join(" · ");
            let aviso = CON_CODIGO.contains(&extension(&n).as_str()).then(|| "Este formato puede llevar código que se ejecuta al cargarlo: solo de autores de confianza".to_string());
            Opcion {
                variante: variante(&n),
                elegida: pedido.is_some_and(|p| p == clave || l.iter().any(|x| x.0 == p)),
                bytes: l.iter().map(|x| x.1.bytes).sum(),
                origen: origen_hf(repo, l[0].0, commit, l[0].1.sha256.clone(), true),
                archivos: l.iter().map(|(k, r)| pieza_hf(repo, commit, k, r)).collect(),
                nombre: n,
                detalle,
                clave,
                aviso,
                tengo: None,
            }
        })
        .collect()
}

fn pagina_hf(repo: &str, commit: Option<&str>, pedido: Option<&str>, todos: &Origenes, hay: &[String]) -> Result<Pagina> {
    let v = noticias::hf(&format!("{HF}/{repo}")).map_err(|e| if format!("{e:#}").contains("ha respondido 401") { anyhow::anyhow!("ese repo no existe o es privado") } else { e })?;
    let commit = commit.or(v["sha"].as_str()).context("Hugging Face no dice su versión")?;
    let a = arbol(repo, commit)?;
    let mut opciones = opciones_hf(repo, commit, &a, pedido);
    let cerrada = !matches!(v["gated"], Value::Bool(false) | Value::Null) && opciones.first().and_then(|o| o.archivos.first()).is_some_and(|p| !se_deja(p));
    let configuracion = a.iter().filter(|(k, r)| CONFIGURACION.contains(&extension(k).as_str()) && !es_texto(k) && !ultimo(k).starts_with('.') && r.bytes < 100_000_000).map(|(k, r)| pieza_hf(repo, commit, k, r)).collect();
    let codigo = a.keys().filter(|k| k.ends_with(".py")).cloned().collect();
    let principal = opciones.iter().find(|o| o.elegida).or(opciones.first()).map(|o| o.clave.clone()).unwrap_or_default();
    // Si sustituye a uno de aquí, a su lado.
    let hermano = todos.iter().find(|(_, o)| o.archivo.is_some() && o.repo.as_deref().is_some_and(|r| r == repo || sustituye(r, repo))).and_then(|(k, _)| {
        // Y en la misma variante que se usa.
        let suya = variante(&nombre_de(Path::new(k)));
        if suya.is_some() && !opciones.iter().any(|o| o.elegida) {
            let mut iguales = opciones.iter_mut().filter(|o| o.variante == suya);
            if let (Some(o), None) = (iguales.next(), iguales.next()) {
                o.elegida = true;
            }
        }
        let k = Path::new(k).parent()?.to_string_lossy().into_owned();
        let k = k.split_once("\\Modelos\\")?.1.to_string();
        let b = hay.iter().filter(|b| k.starts_with(&format!("{b}\\"))).max_by_key(|b| b.len())?;
        Some((b.clone(), k[b.len() + 1..].to_string()))
    });
    let nombre = ultimo(repo);
    let limpio = nombre.get(..noticias::sin_envase(repo).len()).unwrap_or(nombre).replace(['-', '_'], " ");
    let (base, carpeta) = hermano.unwrap_or_else(|| (sugerir_base(&[&principal], v["pipeline_tag"].as_str().unwrap_or_default(), "", hay), limpio));
    Ok(Pagina { titulo: repo.into(), url: format!("https://huggingface.co/{repo}"), cerrada, configuracion, codigo, base, carpeta, opciones })
}

/// Si se puede bajar: se pide el primer byte.
fn se_deja(p: &Pieza) -> bool {
    let mut q = crate::novedades::agente(30).get(&p.url).header("Range", "bytes=0-0");
    if let Some(t) = cuentas::token(&p.cuenta) {
        q = q.header("Authorization", format!("Bearer {t}"));
    }
    // Sin respuesta no se sabe: se deja intentarlo.
    q.call().map_or(true, |r| !matches!(r.status().as_u16(), 401 | 403))
}

fn pagina_civitai(modelo: Option<u64>, version: Option<u64>, hay: &[String]) -> Result<Pagina> {
    let (v, version) = civitai(modelo, version)?;
    let id = v["id"].as_u64().context("no se entiende lo que responde Civitai")?;
    let titulo = v["name"].as_str().unwrap_or("?").to_string();
    let versiones = v["modelVersions"].as_array().cloned().unwrap_or_default();
    let pedida = version.or_else(|| versiones.first()?["id"].as_u64());
    let mut opciones = Vec::new();
    for x in versiones.iter().take(MAX_VERSIONES) {
        let (Some(vid), vn) = (x["id"].as_u64(), x["name"].as_str().unwrap_or("?")) else { continue };
        for f in x["files"].as_array().into_iter().flatten() {
            let (Some(n), Some(kb), Some(sha), Some(url)) = (f["name"].as_str(), f["sizeKB"].as_f64(), f.pointer("/hashes/SHA256").and_then(Value::as_str), f["downloadUrl"].as_str()) else { continue };
            // La clave solo se manda a Civitai.
            if !PESOS.contains(&extension(n).as_str()) || !url.starts_with("https://civitai.com/") {
                continue;
            }
            let (sha, bytes) = (sha.to_lowercase(), (kb * 1024.0).round() as u64);
            let principal = f["primary"] == true;
            opciones.push(Opcion {
                clave: format!("{vid}/{}", f["id"]),
                nombre: n.into(),
                detalle: [vn, x["baseModel"].as_str().unwrap_or_default()].into_iter().filter(|t| !t.is_empty()).collect::<Vec<_>>().join(" · "),
                bytes,
                variante: f.pointer("/metadata/fp").and_then(Value::as_str).map(str::to_string).or_else(|| variante(n)),
                tengo: None,
                aviso: CON_CODIGO.contains(&extension(n).as_str()).then(|| "Este formato puede llevar código que se ejecuta al cargarlo: solo de autores de confianza".into()),
                elegida: Some(vid) == pedida && principal,
                origen: origen_civitai(id, vid, format!("{titulo} · {vn}"), &sha, false),
                archivos: vec![Pieza { url: url.into(), cuenta: cuentas::CIVITAI.into(), archivo: Archivo { remoto: n.into(), local: PathBuf::new(), bytes, sha256: Some(sha), oid: String::new() } }],
            });
        }
    }
    let base_de = versiones.iter().find(|x| x["id"].as_u64() == pedida).and_then(|x| x["baseModel"].as_str()).unwrap_or_default().to_string();
    let tipo = v["type"].as_str().unwrap_or_default();
    // `Flux.2 Klein 9B` → la carpeta «Flux 2», si ya hay una así.
    let base = sugerir_base(&[], "text-to-image", tipo, hay);
    Ok(Pagina { titulo, url: format!("https://civitai.com/models/{id}"), cerrada: false, configuracion: vec![], codigo: vec![], carpeta: base_de.replace(['.', '/', ':'], " "), base, opciones })
}

fn pagina(st: &App, enlace: &str) -> Result<Pagina> {
    let todos = leer_origenes(st.datos.dir())?;
    let hay = bases(&st.raiz.raiz.join("Modelos"));
    let mut p = match entender(enlace)? {
        Enlace::Hf { repo, commit, archivo } => pagina_hf(&repo, commit.as_deref(), archivo.as_deref(), &todos, &hay)?,
        Enlace::Civitai { modelo, version } => pagina_civitai(modelo, version, &hay)?,
    };
    ensure!(!p.opciones.is_empty(), "en esa página no hay ningún archivo de modelo que se pueda bajar");
    for o in &mut p.opciones {
        let sha = o.archivos[0].archivo.sha256.as_ref();
        o.tengo = todos.iter().find(|(k, x)| sha.is_some() && x.sha256.as_ref() == sha && Path::new(k).is_file()).map(|(k, _)| k.clone());
    }
    Ok(p)
}

/// Las carpetas que ya hay dentro de una.
fn carpetas_en(d: &Path) -> Vec<String> {
    let mut v: Vec<String> = std::fs::read_dir(d).into_iter().flatten().flatten().filter(|e| e.path().is_dir()).map(|e| e.file_name().to_string_lossy().into_owned()).filter(|n| !n.starts_with('.')).collect();
    v.sort_by_key(|x| x.to_lowercase());
    v
}

/// Qué hay en un enlace, para elegir. No baja nada.
pub fn mirar(st: &App, enlace: &str) -> Result<Value> {
    let p = pagina(st, enlace)?;
    let modelos = st.raiz.raiz.join("Modelos");
    let hay = bases(&modelos);
    // La carpeta que ya exista con ese principio (`Flux 2` para `Flux 2 Klein 9B`).
    let dentro = carpetas_en(&modelos.join(&p.base));
    let carpeta = dentro.iter().filter(|d| p.carpeta.to_lowercase().starts_with(&d.to_lowercase())).max_by_key(|d| d.len()).unwrap_or(&p.carpeta).clone();
    Ok(json!({
        "titulo": p.titulo, "url": p.url, "cerrada": p.cerrada, "opciones": p.opciones, "codigo": p.codigo,
        "configuracion": p.configuracion.iter().map(|c| c.archivo.bytes).sum::<u64>(),
        "base": p.base, "carpeta": carpeta,
        "bases": hay.iter().map(|b| json!({ "ruta": b, "carpetas": carpetas_en(&modelos.join(b)) })).collect::<Vec<_>>(),
        "libre": klab_core::disco::libre(&modelos)?,
    }))
}

/// Dónde va cada archivo de lo que se ha elegido.
fn preparar(p: &Pagina, q: &Pedido, modelos: &Path) -> Result<Descarga> {
    ensure!(bases(modelos).contains(&q.base), "no existe esa carpeta de modelos");
    let carpeta = q.carpeta.trim().trim_matches('\\').to_string();
    ensure!(carpeta.is_empty() || carpeta.split('\\').all(vale), "ese nombre de carpeta no vale");
    let destino = modelos.join(&q.base).join(&carpeta);
    let elegidas: Vec<&Opcion> = p.opciones.iter().filter(|o| q.claves.contains(&o.clave)).collect();
    ensure!(!elegidas.is_empty() && elegidas.len() == q.claves.len(), "elige qué descargar");
    if let Some(t) = elegidas.iter().find_map(|o| o.tengo.as_ref()) {
        bail!("ya lo tienes en {t}");
    }
    let mut piezas: Vec<Pieza> = Vec::new();
    let mut origenes = Origenes::new();
    // Con su configuración, cada cosa en la carpeta que le toca; sin ella, los pesos sueltos.
    let dirs: Vec<&str> = elegidas.iter().map(|o| o.clave.rsplit_once('/').map_or("", |x| x.0)).collect();
    let en = |r: &str, d: &str| d.is_empty() || r.starts_with(&format!("{d}/"));
    let mut comun = dirs.iter().skip(1).fold(dirs[0].to_string(), |a, d| a.split('/').zip(d.split('/')).take_while(|(x, y)| x == y).map(|x| x.0).collect::<Vec<_>>().join("/"));
    // Los ONNX suelen ir en `onnx/`, con la configuración en la raíz: se deja igual que en el repo.
    if q.configuracion && !p.configuracion.iter().any(|c| en(&c.archivo.remoto, &comun)) {
        comun.clear();
    }
    let local = |remoto: &str| -> Result<PathBuf> {
        let rel = if q.configuracion { remoto.strip_prefix(&comun).unwrap_or(remoto).trim_start_matches('/') } else { ultimo(remoto) };
        ensure!(rel.split('/').all(vale), "{remoto} tiene un nombre que aquí no vale");
        Ok(destino.join(rel.replace('/', "\\")))
    };
    for o in &elegidas {
        for (i, x) in o.archivos.iter().enumerate() {
            let mut x = x.clone();
            x.archivo.local = local(&x.archivo.remoto)?;
            if i == 0 {
                origenes.insert(x.archivo.local.display().to_string(), o.origen.clone());
            }
            piezas.push(x);
        }
    }
    if let Some(n) = q.nombre.as_ref().map(|n| n.trim()).filter(|n| !n.is_empty()) {
        ensure!(piezas.len() == 1 && !q.configuracion, "solo se le puede cambiar el nombre a un archivo suelto");
        ensure!(vale(n) && extension(n) == extension(&piezas[0].archivo.remoto), "el nombre tiene que valer en Windows y acabar igual que el suyo");
        let nuevo = destino.join(n);
        origenes = origenes.into_values().map(|o| (nuevo.display().to_string(), o)).collect();
        piezas[0].archivo.local = nuevo;
    }
    if q.configuracion {
        // Los de las carpetas de lo elegido, sin los de otros pesos que no se bajan.
        let ajenas: Vec<&str> = p.opciones.iter().filter(|o| !q.claves.contains(&o.clave)).filter_map(|o| Some(o.clave.rsplit_once('/')?.0)).filter(|d| !dirs.contains(d)).collect();
        for c in p.configuracion.iter().filter(|c| en(&c.archivo.remoto, &comun) && !ajenas.iter().any(|d| en(&c.archivo.remoto, d))) {
            let mut c = c.clone();
            c.archivo.local = local(&c.archivo.remoto)?;
            piezas.push(c);
        }
    }
    let mut vistos = BTreeSet::new();
    for x in &piezas {
        ensure!(vistos.insert(x.archivo.local.to_string_lossy().to_lowercase()), "hay dos archivos que se llamarían igual: {}", nombre_de(&x.archivo.local));
        ensure!(!x.archivo.local.exists(), "ya existe {}", x.archivo.local.display());
    }
    let nombre = if elegidas.len() == 1 { nombre_de(&piezas[0].archivo.local).rsplit_once('.').map_or_else(String::new, |x| TROZO.captures(&nombre_de(&piezas[0].archivo.local)).map_or(x.0.to_string(), |c| c[1].to_string())) } else { p.titulo.clone() };
    Ok(Descarga { nombre, url: p.url.clone(), bytes: piezas.iter().map(|x| x.archivo.bytes).sum(), destino, piezas, origenes, parada: false })
}

/// Dónde se va dejando una descarga mientras no está entera.
fn aparte(modelos: &Path, id: &str) -> PathBuf {
    modelos.join("Descargas").join(format!("nuevo-{}", &hex(ring::digest::digest(&ring::digest::SHA256, id.as_bytes()).as_ref())[..12]))
}

/// Lo que ya se ha bajado.
pub(super) fn hecho(modelos: &Path, id: &str) -> u64 {
    let mut n = 0;
    recorrer(&aparte(modelos, id), &mut |_, b| n += b);
    n
}

impl Obra<'_> {
    fn descargar(&mut self, id: &str, d: &Descarga) -> Result<String> {
        let modelos = self.modelos();
        let aqui = aparte(&modelos, id);
        std::fs::create_dir_all(&aqui)?;
        let en = |i: usize, p: &Pieza| aqui.join(format!("{i}-{}", ultimo(&p.archivo.remoto)));
        // Las que ya estaban en su sitio cuando algo la cortó mientras se ponían.
        let puesta = |i: usize, p: &Pieza| !en(i, p).is_file() && std::fs::metadata(&p.archivo.local).is_ok_and(|m| m.is_file() && m.len() == p.archivo.bytes);
        let puestas: u64 = d.piezas.iter().enumerate().filter(|(i, p)| puesta(*i, p)).map(|(_, p)| p.archivo.bytes).sum();
        let falta = d.bytes.saturating_sub(hecho(&modelos, id) + puestas);
        let libre = klab_core::disco::libre(&modelos)?;
        ensure!(libre > falta + MARGEN, "no cabe: hay {} libres y hacen falta {}", tamano(libre), tamano(falta + MARGEN));
        let mut hechos = 0;
        for (i, p) in d.piezas.iter().enumerate() {
            if !en(i, p).is_file() && !puesta(i, p) {
                self.bajar(&p.url, &p.cuenta, &p.archivo, &en(i, p), (hechos, d.bytes))?;
            }
            hechos += p.archivo.bytes;
        }
        self.paso("Poniéndolo en su sitio")?;
        for (i, p) in d.piezas.iter().enumerate() {
            ensure!(puesta(i, p) || !p.archivo.local.exists(), "ya existe {}", p.archivo.local.display());
        }
        let mut origenes = d.origenes.clone();
        for (i, p) in d.piezas.iter().enumerate() {
            if !puesta(i, p) {
                std::fs::create_dir_all(p.archivo.local.parent().unwrap_or(&d.destino))?;
                std::fs::rename(en(i, p), &p.archivo.local)?;
            }
            // La suma que su página no enseña, se apunta ahora.
            if let Some(o) = origenes.get_mut(&p.archivo.local.display().to_string()).filter(|o| o.sha256.is_none()) {
                o.sha256 = Some(suma(&p.archivo.local, &ring::digest::SHA256, b"")?);
            }
        }
        let (yo, datos) = (&self.st.act_modelos, self.st.datos.dir());
        let bajados: Vec<String> = origenes.values().filter_map(|o| o.repo.clone()).collect();
        yo.cambiar_origenes(datos, |o| o.extend(origenes))?;
        yo.cambiar(datos, |g| {
            // Ya está aquí: deja de ser un modelo nuevo del que avisar.
            g.sustitutos.retain(|s| !bajados.contains(&s.nuevo));
            g.descargas.remove(id)
        })?;
        let _ = std::fs::remove_dir_all(&aqui);
        quitar_vacia(&modelos.join("Descargas"));
        self.st.detalles.olvidar();
        Ok(format!("descargado en {}", d.destino.strip_prefix(&modelos).unwrap_or(&d.destino).display()))
    }
}

pub fn empezar(app: &AppHandle, q: &Pedido) -> Result<()> {
    let st = app.state::<App>();
    let p = pagina(&st, &q.enlace)?;
    ensure!(!p.cerrada, "antes hay que aceptar sus condiciones en {}, con la cuenta puesta en Ajustes", p.url);
    let modelos = st.raiz.raiz.join("Modelos");
    let d = preparar(&p, q, &modelos)?;
    let libre = klab_core::disco::libre(&modelos)?;
    ensure!(libre > d.bytes + MARGEN, "no cabe: hay {} libres y hacen falta {}", tamano(libre), tamano(d.bytes + MARGEN));
    let id = d.piezas[0].archivo.local.strip_prefix(&modelos).unwrap_or(&d.piezas[0].archivo.local).display().to_string();
    ensure!(!st.trabajos.en_marcha(&id_de(&id)), "ya se está descargando");
    st.act_modelos.cambiar(st.datos.dir(), |g| g.descargas.insert(id.clone(), d))?;
    seguir(app, &id)
}

/// Empieza una descarga apuntada, o sigue donde se quedó.
pub fn seguir(app: &AppHandle, id: &str) -> Result<()> {
    let st = app.state::<App>();
    let d = st.act_modelos.con(st.datos.dir(), |g| g.descargas.get(id).cloned()).context("no hay ninguna descarga así")?;
    let k = id.to_string();
    trabajar(app, id.into(), &d.nombre.clone(), &d.url.clone(), format!("Descargar {}", d.nombre), move |o| {
        let parar = |st: &App, si: bool| {
            st.act_modelos.cambiar(st.datos.dir(), |g| {
                if let Some(d) = g.descargas.get_mut(&k) {
                    d.parada = si;
                }
            })
        };
        parar(o.st, false)?;
        let r = o.descargar(&k, &d);
        if r.is_err() && o.st.trabajos.seguir(&o.id).is_err() {
            parar(o.st, true)?;
        }
        r
    })
}

/// Quita una descarga a medias, con lo que ya se había bajado.
pub fn quitar(st: &App, id: &str) -> Result<()> {
    ensure!(!st.trabajos.en_marcha(&id_de(id)), "se está descargando: párala antes");
    st.act_modelos.cambiar(st.datos.dir(), |g| g.descargas.remove(id))?.context("no hay ninguna descarga así")?;
    let modelos = st.raiz.raiz.join("Modelos");
    let dir = aparte(&modelos, id);
    if dir.exists() {
        std::fs::remove_dir_all(&dir)?;
    }
    quitar_vacia(&modelos.join("Descargas"));
    st.trabajos.visto(&id_de(id));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn arbol_de(l: &[(&str, u64)]) -> Arbol {
        l.iter().map(|(k, b)| (k.to_string(), Remoto { bytes: *b, oid: "x".into(), sha256: Some(format!("sha-{k}")) })).collect()
    }

    fn pagina_de(l: &[(&str, u64)]) -> Pagina {
        let a = arbol_de(l);
        Pagina {
            titulo: "a/m".into(),
            url: String::new(),
            cerrada: false,
            opciones: opciones_hf("a/m", "c", &a, None),
            configuracion: a.iter().filter(|(k, _)| k.ends_with(".json")).map(|(k, r)| pieza_hf("a/m", "c", k, r)).collect(),
            codigo: vec![],
            base: String::new(),
            carpeta: String::new(),
        }
    }

    fn pedido(claves: &[&str], configuracion: bool, nombre: Option<&str>) -> Pedido {
        Pedido { enlace: String::new(), claves: claves.iter().map(|x| x.to_string()).collect(), base: "Texto".into(), carpeta: "M".into(), nombre: nombre.map(Into::into), configuracion }
    }

    const M: u64 = 2_000_000;

    #[test]
    fn junta_trozos_y_datos() {
        let o = opciones_hf("a/m", "c", &arbol_de(&[("g-00001-of-00002.gguf", M), ("g-00002-of-00002.gguf", M), ("e.onnx", 10), ("e.onnx.data", M), ("README.md", M), ("mini.bin", 5)]), Some("g-00002-of-00002.gguf"));
        assert_eq!(o.iter().map(|o| (o.clave.as_str(), o.bytes, o.archivos.len(), o.elegida)).collect::<Vec<_>>(), [("e.onnx", M + 10, 2, false), ("g.gguf", 2 * M, 2, true)]);
        assert_eq!(o[1].origen.archivo.as_deref(), Some("g-00001-of-00002.gguf"));
    }

    #[test]
    fn cada_archivo_a_su_sitio() {
        let t = tempfile::tempdir().unwrap();
        let p = pagina_de(&[("x/m.safetensors", M), ("x/config.json", 1), ("x/tok/t.json", 1), ("x/otro/o.safetensors", M), ("x/otro/c.json", 1), ("raiz.json", 1)]);
        let rel = |d: &Descarga| d.piezas.iter().map(|x| x.archivo.local.strip_prefix(t.path()).unwrap().display().to_string()).collect::<Vec<_>>();
        let d = preparar(&p, &pedido(&["x/m.safetensors"], false, None), t.path()).unwrap();
        assert_eq!(rel(&d), ["Texto\\M\\m.safetensors"]);
        assert_eq!(d.nombre, "m");
        let d = preparar(&p, &pedido(&["x/m.safetensors"], true, None), t.path()).unwrap();
        assert_eq!(rel(&d), ["Texto\\M\\m.safetensors", "Texto\\M\\config.json", "Texto\\M\\tok\\t.json"]);
        let onnx = pagina_de(&[("onnx/m.onnx", M), ("config.json", 1), ("otro/o.onnx", M), ("otro/c.json", 1)]);
        assert_eq!(rel(&preparar(&onnx, &pedido(&["onnx/m.onnx"], true, None), t.path()).unwrap()), ["Texto\\M\\onnx\\m.onnx", "Texto\\M\\config.json"]);
        let d = preparar(&p, &pedido(&["x/m.safetensors"], false, Some("Bonito.safetensors")), t.path()).unwrap();
        assert_eq!(rel(&d), ["Texto\\M\\Bonito.safetensors"]);
        assert!(d.origenes.keys().next().unwrap().ends_with("Bonito.safetensors"));
    }

    #[test]
    fn no_se_sale_de_modelos_ni_pisa_nada() {
        let t = tempfile::tempdir().unwrap();
        let p = pagina_de(&[("m.gguf", M)]);
        let con = |f: &dyn Fn(&mut Pedido)| {
            let mut q = pedido(&["m.gguf"], false, None);
            f(&mut q);
            preparar(&p, &q, t.path()).is_err()
        };
        assert!(!con(&|_| {}));
        assert!(con(&|q| q.carpeta = "..\\..\\x".into()));
        assert!(con(&|q| q.carpeta = "C:\\x".into()));
        assert!(con(&|q| q.base = "..".into()));
        assert!(con(&|q| q.nombre = Some("..\\m.gguf".into())));
        assert!(con(&|q| q.nombre = Some("m.exe".into())));
        assert!(con(&|q| q.claves = vec!["otro".into()]));
        std::fs::create_dir_all(t.path().join("Texto\\M")).unwrap();
        std::fs::write(t.path().join("Texto\\M\\m.gguf"), "x").unwrap();
        assert!(con(&|_| {}));
    }

    #[test]
    fn sugiere_donde_va() {
        let hay: Vec<String> = ["Texto", "Imagen\\ComfyUI\\loras", "Imagen\\ComfyUI\\vae", "Imagen\\ComfyUI\\diffusion_models"].map(String::from).into();
        for (r, t, c, v) in [("split_files/vae/x.safetensors", "text-to-image", "", "Imagen\\ComfyUI\\vae"), ("", "text-to-image", "LORA", "Imagen\\ComfyUI\\loras"), ("m.gguf", "translation", "", "Texto"), ("m.safetensors", "text-to-image", "", "Imagen\\ComfyUI\\diffusion_models"), ("m.onnx", "text-to-speech", "", "Voz")] {
            assert_eq!(sugerir_base(&[r], t, c, &hay), v, "{r} {t} {c}");
        }
    }
}
