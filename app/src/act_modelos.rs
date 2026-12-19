//! Actualizar los modelos. Una vez al día se mira si los archivos de cada uno (`datos\origenes.json`) han cambiado en su
//! página. Nada se baja solo: se dice cuánto hay que bajar y, al pedirlo, se descarga aparte, se comprueba su suma, se
//! cambia con sus programas cerrados y se prueba si el programa sabe hacerlo (`comprobar` en su manifiesto). El de antes
//! se queda en `Modelos\Anteriores` hasta que el usuario dice que el nuevo funciona.
//!
//! Siempre es el mismo modelo en la misma variante. Que haya salido otro que lo sustituye es solo un aviso.

mod apuntar;
pub mod descargar;

use std::collections::{BTreeMap, BTreeSet};
use std::io::{Read, Write};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail, ensure};
use klab_core::{Programa, disco::recorrer};
use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use tauri::{AppHandle, Manager};

use crate::novedades::{Cambio, ahora, json_de, pasajero};
use crate::{App, actualizar, cuentas, noticias, reparto};
pub use apuntar::decir;

const CADA_S: f64 = 24.0 * 3600.0;
/// Si no se ha podido (sin conexión), se repite antes.
const REPETIR_S: f64 = 3600.0;
/// Un fallo de la conexión no se enseña hasta que dura esto.
const FALLO_LARGO_S: f64 = 24.0 * 3600.0;
/// Lo que tiene que quedar libre en el disco además de la descarga.
const MARGEN: u64 = 5_000_000_000;
/// Un archivo nuevo que no llega a esto y está junto al modelo se baja también: suele hacerle falta.
const PEQUENO: u64 = 1_000_000;
/// Los intentos seguidos de una descarga sin avanzar nada.
const INTENTOS: u32 = 10;
const SIN_VENTANA: u32 = 0x0800_0000;

// ---------- Lo que se guarda ----------

/// De dónde salió un modelo. Lo que K-Lab no usa se conserva.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Origen {
    #[serde(skip_serializing_if = "Option::is_none")]
    repo: Option<String>,
    /// Su ruta en el repo. Sin ella, es un repo entero de la caché de Hugging Face.
    #[serde(skip_serializing_if = "Option::is_none")]
    archivo: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    commit: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    sha256: Option<String>,
    /// Lo hizo un programa a partir del modelo: no está en su página.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    preparado: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    civitai: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    version: Option<u64>,
    #[serde(flatten)]
    resto: Map<String, Value>,
}

type Origenes = BTreeMap<String, Origen>;

/// Un archivo que hay que bajar y dónde va.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Archivo {
    remoto: String,
    local: PathBuf,
    bytes: u64,
    /// Los repos con condiciones la ocultan a quien no tiene cuenta.
    sha256: Option<String>,
    /// La de git, para los archivos pequeños.
    oid: String,
}

/// Lo que ha cambiado en la página de un modelo.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Nueva {
    repo: String,
    nombre: String,
    commit: String,
    fecha: String,
    bytes: u64,
    archivos: Vec<Archivo>,
    cambios: Vec<Cambio>,
    avisos: Vec<String>,
    /// Por qué no se puede actualizar desde aquí.
    a_mano: Option<String>,
    /// Hay que haber aceptado sus condiciones con una cuenta.
    pide_cuenta: bool,
    /// Los programas que lo usan.
    usan: Vec<String>,
}

/// Un modelo más nuevo que sustituye a uno de aquí. Solo se enseña.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Sustituto {
    url: String,
    /// El de aquí y el que ha salido.
    de: String,
    nuevo: String,
    fecha: String,
}

/// El de antes, guardado hasta que se diga que el nuevo funciona.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Anterior {
    nombre: String,
    cuando: f64,
    bytes: u64,
    commit: String,
    usan: Vec<String>,
    /// K-Lab ha podido probar el nuevo con su programa.
    probado: bool,
    /// Dónde va cada archivo y dónde está el de antes; sin él, el archivo no existía.
    archivos: Vec<(PathBuf, Option<PathBuf>)>,
    origenes: Origenes,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct Fallo {
    nombre: String,
    motivo: String,
    desde: f64,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Guardado {
    cuando: f64,
    intento: f64,
    nuevas: BTreeMap<String, Nueva>,
    /// El commit de cada página cuando se comparó: si no cambia, vale lo de entonces.
    vistos: BTreeMap<String, String>,
    sustitutos: Vec<Sustituto>,
    anteriores: BTreeMap<String, Anterior>,
    fallos: BTreeMap<String, Fallo>,
    /// Lo que el usuario no quiere: la dirección de un sustituto, `repo@commit`, o `origen:<ruta>` (no sabe de dónde salió).
    descartados: BTreeSet<String>,
    /// Los que no se sabe de dónde salieron.
    perdidos: BTreeMap<String, apuntar::Perdido>,
    /// Las descargas sin acabar, por el sitio al que van.
    descargas: BTreeMap<String, descargar::Descarga>,
}

#[derive(Default)]
pub struct ActModelos {
    todo: Mutex<Option<Guardado>>,
    mirando: AtomicBool,
    origenes: Mutex<()>,
    /// El nombre y la página de cada uno de los que tienen un trabajo: al acabar puede no quedar nada más de él.
    nombres: Mutex<BTreeMap<String, (String, String)>>,
}

/// El nombre de sus trabajos en la cola de actualizaciones.
fn id_de(repo: &str) -> String {
    format!("modelo:{repo}")
}

pub fn escribir(ruta: &Path, v: &impl Serialize) -> Result<()> {
    let tmp = ruta.with_extension("json.tmp");
    std::fs::write(&tmp, serde_json::to_vec_pretty(v)?)?;
    Ok(std::fs::rename(&tmp, ruta)?)
}

fn leer_origenes(datos: &Path) -> Result<Origenes> {
    let f = datos.join("origenes.json");
    if !f.is_file() {
        return Ok(Origenes::new());
    }
    serde_json::from_slice(&std::fs::read(&f)?).context("no se entiende origenes.json")
}

impl ActModelos {
    fn con<T>(&self, datos: &Path, f: impl FnOnce(&mut Guardado) -> T) -> T {
        let mut g = self.todo.lock().unwrap();
        f(g.get_or_insert_with(|| std::fs::read(datos.join("modelos.json")).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()))
    }

    /// Cambia algo y lo guarda.
    fn cambiar<T>(&self, datos: &Path, f: impl FnOnce(&mut Guardado) -> T) -> Result<T> {
        self.con(datos, |g| {
            let r = f(g);
            escribir(&datos.join("modelos.json"), g).context("no se pudo guardar lo de los modelos")?;
            Ok(r)
        })
    }

    fn cambiar_origenes(&self, datos: &Path, f: impl FnOnce(&mut Origenes)) -> Result<()> {
        let _uno = self.origenes.lock().unwrap();
        let mut o = leer_origenes(datos)?;
        f(&mut o);
        escribir(&datos.join("origenes.json"), &o).context("no se pudo guardar origenes.json")
    }

    /// Para la interfaz.
    pub fn ver(&self, st: &App) -> Value {
        let con_cuenta = cuentas::hay(cuentas::HF);
        self.con(st.datos.dir(), |g| {
            let nuevas: Vec<Value> = g
                .nuevas
                .values()
                .filter(|n| !g.descartados.contains(&format!("{}@{}", n.repo, n.commit)) && !g.anteriores.contains_key(&n.repo))
                .map(|n| {
                    let a_mano = n.a_mano.clone().or_else(|| (n.pide_cuenta && !con_cuenta).then(|| "Pide una cuenta de Hugging Face: ponla en Ajustes".to_string()));
                    json!({ "repo": n.repo, "nombre": n.nombre, "commit": n.commit, "fecha": n.fecha, "bytes": n.bytes, "archivos": n.archivos.len(), "cambios": n.cambios, "avisos": n.avisos, "a_mano": a_mano, "usan": n.usan, "modelos": n.archivos.iter().map(|a| &a.local).collect::<Vec<_>>() })
                })
                .collect();
            json!({
                "cuando": g.cuando,
                "mirando": self.mirando.load(Ordering::Relaxed),
                "nuevas": nuevas,
                "perdidos": g.perdidos.iter().filter(|(k, _)| !g.descartados.contains(&format!("origen:{k}"))).map(|(k, p)| json!({ "ruta": k, "nombre": p.nombre, "bytes": p.bytes })).collect::<Vec<_>>(),
                "descargas": g.descargas.iter().filter(|(k, _)| !st.trabajos.en_marcha(&id_de(k))).map(|(k, d)| json!({ "id": k, "nombre": d.nombre, "url": d.url, "bytes": d.bytes, "hecho": descargar::hecho(&st.raiz.raiz.join("Modelos"), k) })).collect::<Vec<_>>(),
                "sustitutos": g.sustitutos.iter().filter(|s| !g.descartados.contains(&s.url)).collect::<Vec<_>>(),
                "anteriores": g.anteriores.iter().map(|(r, a)| json!({ "repo": r, "nombre": a.nombre, "cuando": a.cuando, "bytes": a.bytes, "probado": a.probado, "usan": a.usan })).collect::<Vec<_>>(),
                "fallos": g.fallos.iter().filter(|(_, f)| !pasajero(&f.motivo) || ahora() - f.desde > FALLO_LARGO_S).map(|(r, f)| json!({ "repo": r, "nombre": f.nombre, "motivo": f.motivo, "desde": f.desde })).collect::<Vec<_>>(),
                "trabajos": self.nombres.lock().unwrap().iter().filter_map(|(r, (n, url))| {
                    let mut t = json!(st.trabajos.de(&id_de(r))?);
                    t["nombre"] = json!(n);
                    t["url"] = json!(url);
                    Some((r.clone(), t))
                }).collect::<Map<_, _>>(),
            })
        })
    }

    /// No volver a enseñar un sustituto o unos archivos nuevos (hasta que haya otros).
    pub fn descartar(&self, datos: &Path, que: &str) -> Result<()> {
        self.cambiar(datos, |g| {
            let clave = g.nuevas.get(que).map_or_else(|| que.to_string(), |n| format!("{}@{}", n.repo, n.commit));
            g.descartados.insert(clave);
        })
    }
}

/// Borra un modelo de la lista: sus archivos, o su carpeta si es de la caché. La interfaz ya ha preguntado.
pub fn borrar(st: &App, ruta: &str) -> Result<()> {
    use std::os::windows::fs::OpenOptionsExt;
    let m = st.detalles.modelos(&st.manifiestos(), &st.raiz, true).into_iter().find(|m| m.ruta == ruta).context("ese modelo ya no está")?;
    let l = klab_core::modelos::archivos_de(Path::new(&m.ruta));
    ensure!(!l.is_empty(), "ese modelo ya no está");
    let carpeta = Path::new(&m.ruta).is_dir();
    if carpeta {
        ensure!(m.grupo == "Hugging Face" && l[0].file_name().is_some_and(|n| n.to_string_lossy().starts_with("models--")), "eso no es un modelo");
    }
    // Antes de borrar ninguno: si uno está en uso, se quedaría a medias.
    let mut todos = Vec::new();
    for f in &l {
        if carpeta { klab_core::disco::recorrer(f, &mut |p, _| todos.push(p.to_path_buf())) } else { todos.push(f.clone()) }
    }
    for f in &todos {
        std::fs::OpenOptions::new().read(true).share_mode(0).open(f).with_context(|| format!("no se ha borrado nada: lo está usando un programa ({})", f.file_name().unwrap_or_default().to_string_lossy()))?;
    }
    for f in &l {
        if carpeta { std::fs::remove_dir_all(f) } else { std::fs::remove_file(f) }.with_context(|| format!("no se ha podido borrar {}", f.display()))?;
    }
    // La carpeta que se queda vacía, también; las de las categorías, no.
    let modelos = st.raiz.raiz.join("Modelos");
    let mut d = Path::new(&m.ruta).parent();
    while let Some(x) = d.filter(|x| !carpeta && x.strip_prefix(&modelos).is_ok_and(|r| r.components().count() > 1) && std::fs::read_dir(x).is_ok_and(|mut r| r.next().is_none())) {
        std::fs::remove_dir(x)?;
        d = x.parent();
    }
    st.detalles.olvidar();
    st.act_modelos.cambiar_origenes(st.datos.dir(), |o| {
        o.remove(&m.ruta);
    })
}

// ---------- Comparar ----------

#[derive(Clone, Debug, PartialEq)]
struct Remoto {
    bytes: u64,
    oid: String,
    sha256: Option<String>,
}

type Arbol = BTreeMap<String, Remoto>;

const HF: &str = "https://huggingface.co/api/models";
/// Delante de la suma de git de un archivo grande cuya suma de verdad esconde la página: esa es la de su ficha, no la suya.
const OCULTA: &str = "lfs:";

fn url_hf(repo: &str, commit: &str, ruta: &str) -> String {
    format!("https://huggingface.co/{repo}/resolve/{commit}/{}", ruta.split('/').map(escapar).collect::<Vec<_>>().join("/"))
}

fn arbol(repo: &str, commit: &str) -> Result<Arbol> {
    let v = noticias::hf(&format!("{HF}/{repo}/tree/{commit}?recursive=true"))?;
    Ok(v.as_array()
        .context("no se entiende la lista de archivos")?
        .iter()
        .filter(|x| x["type"] == "file")
        .filter_map(|x| {
            let sha256 = x["lfs"]["oid"].as_str().filter(|s| s.len() == 64 && s.chars().all(|c| c.is_ascii_hexdigit())).map(str::to_string);
            let oculta = sha256.is_none() && x["lfs"].is_object();
            Some((x["path"].as_str()?.to_string(), Remoto { bytes: x["size"].as_u64()?, oid: format!("{}{}", if oculta { OCULTA } else { "" }, x["oid"].as_str().unwrap_or_default()), sha256 }))
        })
        .collect())
}

static TROZO: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^(.*)-\d{5}-of-(\d{5,6})(\.\w+)$").unwrap());

/// Lo que acompaña a un modelo y no cambia cómo funciona.
fn es_texto(ruta: &str) -> bool {
    let n = ruta.rsplit(['/', '\\']).next().unwrap_or(ruta).to_lowercase();
    n.starts_with("license") || n.starts_with("notice") || n == ".gitattributes" || n == ".gitignore" || [".md", ".png", ".jpg", ".jpeg", ".gif", ".webp", ".svg", ".mp4", ".pdf"].iter().any(|e| n.ends_with(e))
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

/// La suma de un archivo; `antes`, lo que va delante (git pone una cabecera).
fn suma(f: &Path, tipo: &'static ring::digest::Algorithm, antes: &[u8]) -> Result<String> {
    let mut c = ring::digest::Context::new(tipo);
    c.update(antes);
    let mut h = std::fs::File::open(f).with_context(|| format!("no se puede leer {}", f.display()))?;
    let mut b = vec![0; 4 << 20];
    loop {
        match h.read(&mut b)? {
            0 => return Ok(hex(c.finish().as_ref())),
            n => c.update(&b[..n]),
        }
    }
}

/// Si un archivo de aquí es ese del repo.
fn es_igual(f: &Path, r: &Remoto) -> Result<bool> {
    let n = std::fs::metadata(f)?.len();
    if n != r.bytes {
        return Ok(false);
    }
    match &r.sha256 {
        Some(s) => Ok(suma(f, &ring::digest::SHA256, b"")? == *s),
        None => Ok(r.oid.len() != 40 || suma(f, &ring::digest::SHA1_FOR_LEGACY_USE_ONLY, format!("blob {n}\0").as_bytes())? == r.oid),
    }
}

#[derive(Debug, Default)]
struct Diferencia {
    archivos: Vec<Archivo>,
    avisos: Vec<String>,
    a_mano: Option<String>,
}

fn nombre_de(p: &Path) -> String {
    p.file_name().unwrap_or_default().to_string_lossy().into_owned()
}

/// Qué archivos de un modelo son otros en su página. `viejo` es el repo cuando se bajó, si aún se puede ver.
/// `exclusiva`: la carpeta es solo de ese modelo, así que lo que hay en ella es suyo (config.json, el vocabulario...).
fn comparar(suyos: &[(PathBuf, Origen)], viejo: Option<&Arbol>, nuevo: &Arbol, exclusiva: &dyn Fn(&Path) -> bool) -> Result<Diferencia> {
    let mut d = Diferencia::default();
    let mut vistos: BTreeSet<PathBuf> = BTreeSet::new();
    let poner = |d: &mut Diferencia, remoto: &str, local: PathBuf, r: &Remoto| {
        if !d.archivos.iter().any(|a| a.local == local) {
            d.archivos.push(Archivo { remoto: remoto.into(), local, bytes: r.bytes, sha256: r.sha256.clone(), oid: r.oid.clone() });
        }
    };
    // Los pesos.
    for (local, o) in suyos {
        let Some(remoto) = &o.archivo else { continue };
        // Un modelo en trozos se apunta por el primero: con él van los demás.
        let trozos: Vec<(String, PathBuf)> = match (TROZO.captures(remoto), TROZO.captures(&nombre_de(local))) {
            (Some(r), Some(l)) => {
                let n: u32 = r[2].parse().unwrap_or(1);
                (1..=n).map(|i| (format!("{}-{i:05}-of-{}{}", &r[1], &r[2], &r[3]), local.with_file_name(format!("{}-{i:05}-of-{}{}", &l[1], &l[2], &l[3])))).collect()
            }
            _ => vec![(remoto.clone(), local.clone())],
        };
        for (i, (remoto, local)) in trozos.into_iter().enumerate() {
            vistos.insert(local.clone());
            let Some(r) = nuevo.get(&remoto) else {
                d.a_mano = Some(format!("Su página ya no tiene {}: hay que mirar allí cuál lo sustituye", remoto.rsplit('/').next().unwrap_or(&remoto)));
                continue;
            };
            let cambia = match (viejo.and_then(|v| v.get(&remoto)), &o.sha256, &r.sha256) {
                (Some(v), _, _) => v.oid != r.oid || v.bytes != r.bytes,
                (None, Some(a), Some(b)) if i == 0 => a != b,
                _ => std::fs::metadata(&local).map(|m| m.len()).ok() != Some(r.bytes),
            };
            if cambia {
                poner(&mut d, &remoto, local, r);
            }
        }
    }
    // Lo que los acompaña en su carpeta.
    for (local, o) in suyos {
        let (Some(remoto), Some(dir)) = (&o.archivo, local.parent()) else { continue };
        if !exclusiva(dir) {
            continue;
        }
        let base = remoto.rsplit_once('/').map_or(String::new(), |(d, _)| format!("{d}/"));
        let mut junto = Vec::new();
        recorrer(dir, &mut |f, _| junto.push(f.to_path_buf()));
        let mut dedicada = false;
        for f in junto {
            let rel = f.strip_prefix(dir).unwrap_or(&f).to_string_lossy().replace('\\', "/");
            let ruta = format!("{base}{rel}");
            let Some(r) = nuevo.get(&ruta) else { continue };
            if !vistos.insert(f.clone()) {
                continue;
            }
            dedicada |= !es_texto(&ruta);
            let antes = viejo.and_then(|v| v.get(&ruta));
            if antes.is_some_and(|a| a == r) || es_igual(&f, r)? {
                continue;
            }
            // Ni el de ahora ni el de cuando se bajó: lo ha cambiado alguien aquí.
            if let Some(a) = antes
                && !es_igual(&f, a)?
            {
                d.avisos.push(format!("{rel} está cambiado en este PC: se deja como está"));
                continue;
            }
            poner(&mut d, &ruta, f, r);
        }
        if let (true, Some(v)) = (dedicada, viejo) {
            for (ruta, r) in nuevo.iter().filter(|(k, r)| r.bytes < PEQUENO && !v.contains_key(*k) && !es_texto(k)) {
                let Some(n) = ruta.strip_prefix(&base).filter(|n| !n.is_empty() && n.chars().all(|c| c.is_ascii_alphanumeric() || "._-".contains(c)) && !n.starts_with('.')) else { continue };
                if !dir.join(n).exists() {
                    poner(&mut d, ruta, dir.join(n), r);
                }
            }
        }
    }
    // Si solo cambian los textos, no hay nada que actualizar.
    if d.archivos.iter().all(|a| es_texto(&a.remoto)) {
        d.archivos.clear();
        d.avisos.clear();
    }
    let codigo: Vec<&str> = d.archivos.iter().filter(|a| a.remoto.ends_with(".py")).map(|a| a.remoto.as_str()).collect();
    if !codigo.is_empty() {
        d.avisos.push(format!("Cambia también código que se ejecuta en este PC: {}", codigo.join(", ")));
    }
    Ok(d)
}

/// Cómo se llama un modelo aquí: su carpeta, si es solo suya; si no, su repo.
fn nombrar(repo: &str, todos: &Origenes) -> String {
    let carpeta = |r: &str| Path::new(r).parent().map(nombre_de).unwrap_or_default();
    let de = |o: &Origen| o.repo.as_deref() == Some(repo) && o.archivo.is_some();
    let mut veces: BTreeMap<String, usize> = BTreeMap::new();
    for (k, _) in todos.iter().filter(|(_, o)| de(o)) {
        *veces.entry(carpeta(k)).or_default() += 1;
    }
    let suya = |c: &String| !todos.iter().any(|(k, o)| !de(o) && !o.preparado && carpeta(k) == *c);
    let generica = |c: &String| ["dit", "vae", "decoder", "loop"].contains(&c.to_lowercase().as_str());
    veces.into_iter().filter(|(c, _)| suya(c) && !generica(c)).max_by_key(|(_, n)| *n).filter(|(_, n)| *n > 1 || todos.values().filter(|o| de(o)).count() == 1).map_or_else(|| repo.rsplit('/').next().unwrap_or(repo).to_string(), |(c, _)| c)
}

/// Lo que cambia entre dos commits de un repo, por sus títulos.
fn commits(repo: &str, desde: &str, hasta: &str) -> Vec<Cambio> {
    let Ok(v) = noticias::hf(&format!("{HF}/{repo}/commits/{hasta}")) else { return Vec::new() };
    let txt = |x: &Value, k: &str| x[k].as_str().unwrap_or_default().to_string();
    v.as_array()
        .into_iter()
        .flatten()
        .take_while(|c| c["id"] != desde)
        .take(20)
        .map(|c| Cambio { titulo: txt(c, "title"), texto: txt(c, "message").chars().take(600).collect(), fecha: txt(c, "date"), url: format!("https://huggingface.co/{repo}/commit/{}", txt(c, "id")) })
        .collect()
}

/// Lo nuevo de un repo, si hay algo. El segundo valor es el commit de su página.
fn mirar_repo(repo: &str, todos: &Origenes, visto: Option<&String>, previa: Option<Nueva>, st: &App) -> Result<(Option<Nueva>, String)> {
    let v = noticias::hf(&format!("{HF}/{repo}")).map_err(|e| if format!("{e:#}").contains("ha respondido 401") { anyhow::anyhow!("su página ya no existe o es privada") } else { e })?;
    let cabeza = v["sha"].as_str().context("Hugging Face no dice su versión")?.to_string();
    let suyos: Vec<(PathBuf, Origen)> = todos.iter().filter(|(_, o)| o.repo.as_deref() == Some(repo) && !o.preparado).map(|(k, o)| (PathBuf::from(k), o.clone())).collect();
    let en_cache = suyos.iter().find(|(_, o)| o.archivo.is_none()).map(|(k, _)| k.clone());
    // Para qué es: de los de la caché, que bajan los programas, no dice nada ni el nombre ni la carpeta.
    if let (Some(k), Some(tarea)) = (&en_cache, v["pipeline_tag"].as_str()) {
        st.act_modelos.cambiar_origenes(st.datos.dir(), |x| {
            if let Some(o) = x.get_mut(&k.display().to_string()) {
                o.resto.insert("tarea".into(), json!(tarea));
            }
        })?;
    }
    let desde = match &en_cache {
        // Sin `refs\main`, su programa pide un commit concreto: no le toca otro.
        Some(k) => match std::fs::read_to_string(k.join("refs").join("main")) {
            Ok(c) => Some(c.trim().to_string()),
            Err(_) => return Ok((None, cabeza)),
        },
        None => suyos.iter().find_map(|(_, o)| o.commit.clone()),
    };
    if desde.as_ref() == Some(&cabeza) && suyos.iter().all(|(_, o)| o.commit.is_none() || o.commit == desde) {
        return Ok((None, cabeza));
    }
    // Lo de la última vez, si ni la página ni lo de aquí han cambiado.
    let huella = format!("{}..{cabeza}", desde.as_deref().unwrap_or(""));
    if visto == Some(&huella) {
        return Ok((previa, huella));
    }
    let nuevo = arbol(repo, &cabeza)?;
    let viejo = match &desde {
        // Si el historial se ha rehecho, ese commit ya no está: se compara con las sumas.
        Some(c) => match arbol(repo, c) {
            Ok(a) => Some(a),
            Err(e) if pasajero(&format!("{e:#}")) => return Err(e),
            Err(_) => None,
        },
        None => None,
    };
    let mut d = match &en_cache {
        Some(_) => {
            let cambia = viejo.as_ref().is_none_or(|v| nuevo.iter().any(|(k, r)| !es_texto(k) && v.get(k).is_some_and(|a| a != r)));
            Diferencia { a_mano: cambia.then(|| "Está en la caché de Hugging Face: lo baja el programa que lo usa".into()), ..Default::default() }
        }
        None => {
            let pesos = ["gguf", "safetensors", "onnx", "pt", "pth", "ckpt", "bin"];
            let mios: Vec<&str> = suyos.iter().filter_map(|(k, _)| k.to_str()).collect();
            let exclusiva = |dir: &Path| {
                let mut si = !todos.iter().any(|(k, o)| !mios.contains(&k.as_str()) && !o.preparado && Path::new(k).starts_with(dir));
                recorrer(dir, &mut |f, n| {
                    let peso = n > 5 << 20 && f.extension().is_some_and(|e| pesos.iter().any(|p| e.eq_ignore_ascii_case(p)));
                    si &= !peso || TROZO.is_match(&nombre_de(f)) || mios.iter().any(|m| Path::new(m) == f);
                });
                si
            };
            comparar(&suyos, viejo.as_ref(), &nuevo, &exclusiva)?
        }
    };
    if d.archivos.is_empty() && d.a_mano.is_none() {
        return Ok((None, huella));
    }
    if todos.values().any(|o| o.preparado && o.repo.as_deref() == Some(repo)) {
        d.a_mano = Some("Strata tiene su copia preparada: hay que bajarlo y prepararlo desde Strata".into());
    }
    let modelos = st.detalles.modelos(&st.manifiestos(), &st.raiz, false);
    let usan: BTreeSet<String> = modelos.iter().filter(|m| suyos.iter().any(|(k, _)| *k == Path::new(&m.ruta))).flat_map(|m| m.usan.clone()).collect();
    let n = Nueva {
        repo: repo.into(),
        nombre: nombrar(repo, todos),
        fecha: v["lastModified"].as_str().unwrap_or_default().into(),
        bytes: d.archivos.iter().map(|a| a.bytes).sum(),
        cambios: desde.map(|c| commits(repo, &c, &cabeza)).unwrap_or_default(),
        commit: cabeza,
        archivos: d.archivos,
        avisos: d.avisos,
        a_mano: d.a_mano,
        pide_cuenta: !matches!(v["gated"], Value::Bool(false) | Value::Null),
        usan: usan.into_iter().collect(),
    };
    Ok((Some(n), huella))
}

// ---------- Los que sustituyen a otro ----------

/// Un nombre de modelo en piezas: `Qwen4-35B-A3B` → [qwen], versión 4, 35 (miles de millones).
#[derive(Debug, PartialEq)]
struct Nombre {
    palabras: Vec<String>,
    version: Vec<Vec<u64>>,
    tamano: Option<f64>,
}

fn partir(repo: &str) -> Nombre {
    static TAMANO: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^(\d+(?:\.\d+)?)([bm])$").unwrap());
    static EXPERTOS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^a\d+(\.\d+)?b$").unwrap());
    static CON_VERSION: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^([a-z]*?)\.?v?(\d+(?:\.\d+)*)$").unwrap());
    let mut n = Nombre { palabras: vec![], version: vec![], tamano: None };
    for t in noticias::sin_envase(repo).split(['-', '_', ' ']).filter(|t| !t.is_empty()) {
        if let Some(c) = TAMANO.captures(t) {
            let x: f64 = c[1].parse().unwrap_or(0.0);
            n.tamano = n.tamano.or(Some(if &c[2] == "m" { x / 1000.0 } else { x }));
        } else if EXPERTOS.is_match(t) {
        } else if let Some(c) = CON_VERSION.captures(t) {
            if !c[1].is_empty() {
                n.palabras.push(c[1].into());
            }
            n.version.push(c[2].split('.').filter_map(|x| x.parse().ok()).collect());
        } else {
            n.palabras.push(t.into());
        }
    }
    n
}

/// Si `otro` es una versión posterior del mismo modelo, de un tamaño parecido.
fn sustituye(mio: &str, otro: &str) -> bool {
    let (a, b) = (partir(mio), partir(otro));
    let parecido = match (a.tamano, b.tamano) {
        (Some(x), Some(y)) => y / x > 0.4 && y / x < 2.5,
        (None, None) => true,
        _ => false,
    };
    let largo = a.version.len().max(b.version.len());
    // Sin número, es la primera.
    let llenar = |mut v: Vec<Vec<u64>>| {
        v.resize(largo, vec![1]);
        for x in &mut v {
            while x.len() > 1 && x.last() == Some(&0) {
                x.pop();
            }
        }
        v
    };
    parecido && !a.palabras.is_empty() && a.palabras == b.palabras && llenar(b.version) > llenar(a.version)
}

/// Los de cada autor, y los que han salido en Novedades.
fn sustitutos(todos: &Origenes, novedades: &[(String, String)]) -> (Vec<Sustituto>, bool) {
    let repos: BTreeSet<&str> = todos.values().filter_map(|o| o.repo.as_deref()).collect();
    let tengo: BTreeSet<String> = repos.iter().map(|r| noticias::sin_envase(r)).collect();
    let (mut v, mut bien): (Vec<Sustituto>, bool) = (Vec::new(), true);
    let mut pedido: BTreeMap<String, Vec<(String, String)>> = BTreeMap::new();
    for r in &repos {
        let Some((autor, _)) = r.split_once('/') else { continue };
        let Some(palabra) = partir(r).palabras.first().cloned() else { continue };
        let url = format!("{HF}?author={autor}&search={palabra}&sort=createdAt&direction=-1&limit=100");
        let suyos = pedido.entry(url.clone()).or_insert_with(|| match noticias::hf(&url) {
            Ok(l) => l.as_array().into_iter().flatten().filter_map(|m| Some((m["id"].as_str()?.to_string(), m["createdAt"].as_str().unwrap_or_default().to_string()))).collect(),
            Err(_) => {
                bien = false;
                Vec::new()
            }
        });
        // Tiene que haber salido después: `L12` no es una versión posterior de `L6`.
        let mio = suyos.iter().find(|(x, _)| x == r).map(|(_, f)| f.clone());
        // El mejor: el de versión más alta y, de esos, el que está empaquetado igual que el de aquí.
        let mejor = suyos.iter().chain(novedades).filter(|(x, _)| !tengo.contains(&noticias::sin_envase(x)) && sustituye(r, x)).filter(|(_, f)| mio.as_ref().is_none_or(|m| f > m)).max_by_key(|(x, _)| (partir(x).version, noticias::tipo_de(x) == noticias::tipo_de(r), x.split('/').next() == Some(autor)));
        if let Some((x, f)) = mejor
            && !v.iter().any(|s| noticias::sin_envase(&s.nuevo) == noticias::sin_envase(x))
        {
            v.push(Sustituto { url: format!("https://huggingface.co/{x}"), de: nombrar(r, todos), nuevo: x.clone(), fecha: f.clone() });
        }
    }
    (v, bien)
}

/// Una versión posterior de algo de Civitai, para el mismo modelo base.
fn de_civitai(ruta: &str, o: &Origen, v: &Value) -> Option<Sustituto> {
    let versiones = v["modelVersions"].as_array()?;
    let mia = versiones.iter().find(|x| x["id"].as_u64() == o.version)?;
    let cuando = |x: &Value| x["publishedAt"].as_str().unwrap_or_default().to_string();
    let n = versiones.iter().filter(|x| x["baseModel"] == mia["baseModel"] && cuando(x) > cuando(mia)).max_by_key(|x| cuando(x))?;
    Some(Sustituto {
        url: format!("https://civitai.com/models/{}?modelVersionId={}", o.civitai?, n["id"]),
        de: Path::new(ruta).file_stem()?.to_string_lossy().into_owned(),
        nuevo: format!("{} {}", v["name"].as_str().unwrap_or_default(), n["name"].as_str().unwrap_or_default()).trim().into(),
        fecha: cuando(n),
    })
}

// ---------- Mirar ----------

/// Mira todos los modelos, o uno. Lo que falla se apunta y lo demás sigue.
pub fn mirar(app: &AppHandle, solo: Option<&str>) -> Result<()> {
    let st = app.state::<App>();
    let (yo, datos) = (&st.act_modelos, st.datos.dir());
    if yo.mirando.swap(true, Ordering::SeqCst) {
        return Ok(());
    }
    let res = (|| -> Result<()> {
        // Los que han llegado desde la última vez.
        if solo.is_none()
            && let Err(e) = apuntar::apuntar(&st)
        {
            eprintln!("no se han podido apuntar los modelos nuevos: {e:#}");
        }
        let mut todos = leer_origenes(datos)?;
        todos.retain(|k, _| Path::new(k).exists());
        let repos: BTreeSet<&str> = todos.values().filter(|o| !o.preparado).filter_map(|o| o.repo.as_deref()).filter(|r| solo.is_none_or(|s| s == *r)).collect();
        let mut sin_conexion = 0;
        for r in &repos {
            let (visto, previa) = yo.con(datos, |g| (g.vistos.get(*r).cloned(), g.nuevas.get(*r).cloned()));
            let res = mirar_repo(r, &todos, visto.as_ref(), previa, &st);
            yo.con(datos, |g| match res {
                Ok((n, huella)) => {
                    g.fallos.remove(*r);
                    g.vistos.insert(r.to_string(), huella);
                    match n {
                        Some(n) => g.nuevas.insert(r.to_string(), n),
                        None => g.nuevas.remove(*r),
                    };
                }
                // Lo que se sabía sigue valiendo.
                Err(e) => {
                    let motivo = format!("{e:#}");
                    sin_conexion += usize::from(pasajero(&motivo));
                    let desde = g.fallos.get(*r).map_or_else(ahora, |f| f.desde);
                    g.fallos.insert(r.to_string(), Fallo { nombre: nombrar(r, &todos), motivo, desde });
                }
            });
        }
        if solo.is_some() {
            return yo.cambiar(datos, |_| ());
        }
        let (mut otros, bien) = sustitutos(&todos, &st.noticias.repos(datos));
        let mut civitai_bien = true;
        for (k, o) in todos.iter().filter(|(_, o)| o.civitai.is_some()) {
            match json_de(&format!("https://civitai.com/api/v1/models/{}", o.civitai.unwrap_or(0))) {
                Ok(v) => otros.extend(de_civitai(k, o, &v)),
                // Su autor lo ha quitado: no va a haber otra versión.
                Err(e) if format!("{e:#}").starts_with("no existe") => {}
                Err(_) => civitai_bien = false,
            }
        }
        otros.sort_by(|a, b| b.fecha.cmp(&a.fecha));
        yo.cambiar(datos, |g| {
            // Lo que no se ha podido mirar no borra lo que se sabía.
            if !bien || !civitai_bien {
                otros.extend(g.sustitutos.iter().filter(|s| !otros.iter().any(|o| o.url == s.url)).cloned().collect::<Vec<_>>());
            }
            g.sustitutos = otros;
            g.nuevas.retain(|r, _| repos.contains(r.as_str()));
            g.vistos.retain(|r, _| repos.contains(r.as_str()));
            g.fallos.retain(|r, _| repos.contains(r.as_str()));
            g.intento = ahora();
            if sin_conexion * 2 <= repos.len() {
                g.cuando = g.intento;
            }
        })
    })();
    yo.mirando.store(false, Ordering::SeqCst);
    res
}

/// Una vez al día, contando desde la última vez aunque K-Lab se haya cerrado por medio.
/// Sigue con las descargas que cortó un cierre. Las que paró el usuario le esperan.
pub fn reanudar(app: AppHandle) {
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(5));
        let st = app.state::<App>();
        let l: Vec<String> = st.act_modelos.con(st.datos.dir(), |g| g.descargas.iter().filter(|(_, d)| !d.parada).map(|(k, _)| k.clone()).collect());
        for id in l.iter().filter(|id| !st.trabajos.en_marcha(&id_de(id))) {
            if let Err(e) = descargar::seguir(&app, id) {
                eprintln!("no se ha podido reanudar {id}: {e:#}");
            }
        }
    });
}

pub fn vigilar(app: AppHandle) {
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(120));
        loop {
            let st = app.state::<App>();
            let (cuando, intento) = st.act_modelos.con(st.datos.dir(), |g| (g.cuando, g.intento));
            if ahora() - cuando > CADA_S
                && ahora() - intento > REPETIR_S
                && let Err(e) = mirar(&app, None)
            {
                eprintln!("no se han podido comprobar los modelos: {e:#}");
            }
            std::thread::sleep(Duration::from_secs(600));
        }
    });
}

// ---------- Actualizar ----------

/// `istupakov/parakeet` → `istupakov--parakeet`, como nombre de carpeta.
fn carpeta_de(repo: &str) -> String {
    repo.replace('/', "--")
}

struct Obra<'a> {
    app: &'a AppHandle,
    st: &'a App,
    id: String,
    log: std::fs::File,
    ruta_log: PathBuf,
}

impl Obra<'_> {
    fn decir(&mut self, t: &str) {
        let _ = writeln!(self.log, "{t}");
    }

    fn paso(&mut self, t: &str) -> Result<()> {
        self.decir(&format!("── {t}"));
        self.st.trabajos.paso(&self.id, t)
    }

    fn modelos(&self) -> PathBuf {
        self.st.raiz.raiz.join("Modelos")
    }

    /// Un archivo, con curl: sigue donde se quedó si se corta, y vale para los de muchos GB.
    /// `(hechos, total)`: lo que ya había antes de este y lo que suman todos.
    fn bajar(&mut self, url: &str, cuenta: &str, a: &Archivo, a_donde: &Path, (hechos, total): (u64, u64)) -> Result<()> {
        let parte = a_donde.with_extension("part");
        let curl = PathBuf::from(std::env::var("SystemRoot").unwrap_or_else(|_| "C:\\Windows".into())).join("System32").join("curl.exe");
        let nombre = a.remoto.rsplit('/').next().unwrap_or(&a.remoto).to_string();
        let tiene = || std::fs::metadata(&parte).map_or(0, |m| m.len());
        let (mut fallos, mut medido, mut velocidad) = (0, (Instant::now(), tiene()), 0.0);
        self.decir(&format!("{url} ({} bytes)", a.bytes));
        // Otro que esté escribiendo en el mismo archivo lo estropearía.
        if parte.is_file() {
            use std::os::windows::fs::OpenOptionsExt;
            std::fs::OpenOptions::new().read(true).share_mode(0).open(&parte).context("otro programa está usando lo que ya se había bajado")?;
        }
        while tiene() < a.bytes {
            let antes = tiene();
            let mut c = Command::new(&curl);
            c.args(["-L", "--fail", "-sS", "-C", "-", "--connect-timeout", "30", "--speed-limit", "2000", "--speed-time", "60", "-K", "-", "-o"]).arg(&parte).arg(url);
            let mut h = c.stdin(Stdio::piped()).stdout(Stdio::null()).stderr(self.log.try_clone()?).creation_flags(SIN_VENTANA).spawn().context("no se pudo ejecutar curl")?;
            // Si K-Lab se cierra de golpe, se cierra también: si no, seguiría suelto, y al reanudar habría dos.
            let _atado = crate::sandbox::atar(&h)?;
            if let Some(mut s) = h.stdin.take() {
                // La clave, por la entrada: en la línea de órdenes la vería cualquier programa.
                if let Some(t) = cuentas::token(cuenta) {
                    let _ = writeln!(s, "header = \"Authorization: Bearer {t}\"");
                }
            }
            let salida = loop {
                if let Some(s) = h.try_wait()? {
                    break s;
                }
                let ya = tiene();
                if medido.0.elapsed() > Duration::from_secs(2) {
                    velocidad = (ya.saturating_sub(medido.1)) as f64 / medido.0.elapsed().as_secs_f64();
                    medido = (Instant::now(), ya);
                }
                let va = actualizar::Progreso { hecho: hechos + ya, total, velocidad: velocidad as u64 };
                if let Err(e) = self.st.trabajos.bajando(&self.id, &format!("Descargando {nombre}"), Some(va)) {
                    let _ = h.kill();
                    let _ = h.wait();
                    bail!("{e:#}: lo que ya se ha bajado se guarda para seguir");
                }
                std::thread::sleep(Duration::from_millis(500));
            };
            if salida.success() {
                break;
            }
            fallos = if tiene() > antes { 0 } else { fallos + 1 };
            let dicho = std::fs::read_to_string(&self.ruta_log).unwrap_or_default();
            let ultima = dicho.lines().rev().find(|l| l.starts_with("curl:")).unwrap_or("la descarga se ha cortado").to_string();
            ensure!(!["401", "403", "404"].iter().any(|c| ultima.ends_with(c)), "su página no lo deja bajar ({ultima}): puede que pida una cuenta (en Ajustes) o aceptar sus condiciones allí");
            ensure!(fallos < INTENTOS, "no se puede bajar: {ultima}");
            self.decir("Se ha cortado: se sigue donde estaba");
            for _ in 0..(5 * fallos.max(1)) {
                self.st.trabajos.bajando(&self.id, "Se ha cortado la conexión: se sigue en un momento", Some(actualizar::Progreso { hecho: hechos + tiene(), total, velocidad: 0 }))?;
                std::thread::sleep(Duration::from_secs(1));
            }
        }
        self.paso(&format!("Comprobando {nombre}"))?;
        if !es_igual(&parte, &Remoto { bytes: a.bytes, oid: a.oid.clone(), sha256: a.sha256.clone() })? {
            std::fs::remove_file(&parte)?;
            bail!("{nombre} ha llegado mal: se ha borrado y hay que bajarlo otra vez");
        }
        Ok(std::fs::rename(&parte, a_donde)?)
    }

    /// Cierra los que estén en marcha y devuelve cuáles eran.
    fn cerrar(&mut self, usan: &[String]) -> Result<Vec<Programa>> {
        let mut v = Vec::new();
        for p in usan.iter().filter_map(|id| self.st.programa(id)) {
            if self.st.estado_de(&p).encendido {
                self.paso(&format!("Cerrando {}", p.nombre))?;
                // Si este falla, los que ya se han cerrado vuelven.
                if let Err(e) = actualizar::cerrar_y_esperar(self.app, self.st, &p) {
                    self.arrancar(&v);
                    return Err(e);
                }
                v.push(p);
            }
        }
        Ok(v)
    }

    fn arrancar(&mut self, l: &[Programa]) {
        for p in l {
            self.decir(&format!("Volviendo a arrancar {}", p.nombre));
            crate::reposo::reabierto(self.app, p);
            if let Err(e) = crate::ordenes::ejecutar(self.app, "accion", &json!({ "id": p.id, "que": "arrancar" })) {
                self.decir(&format!("ERROR: {} no arranca: {e}", p.nombre));
            }
        }
    }

    /// Prueba el modelo con los programas que saben hacerlo. `false`: ninguno sabe.
    fn probar(&mut self, usan: &[String]) -> Result<bool> {
        let mut probado = false;
        for p in usan.iter().filter_map(|id| self.st.programa(id)) {
            let Some(o) = &p.comprobar else { continue };
            self.paso(&format!("Probándolo con {}", p.nombre))?;
            let _turno = match p.voz.as_ref().and_then(|v| v.recurso.as_ref()) {
                Some(r) => Some(tauri::async_runtime::block_on(reparto::turno_para(self.app, r, "k-lab", "normal", Duration::from_secs(600))).context("la gráfica está ocupada: no se ha podido probar")?),
                None => None,
            };
            let base = p.carpeta(&self.st.raiz);
            let desde = self.log.metadata()?.len() as usize;
            let mut c = Command::new(base.join(&o.ejecutar));
            c.args(&o.argumentos).current_dir(&base).envs(&o.entorno).env("PYTHONUTF8", "1");
            let bien = self.st.trabajos.correr(&self.id, c.stdin(Stdio::null()).stdout(self.log.try_clone()?).stderr(self.log.try_clone()?).creation_flags(SIN_VENTANA))?;
            let dicho = std::fs::read(&self.ruta_log).unwrap_or_default();
            let dicho = String::from_utf8_lossy(dicho.get(desde..).unwrap_or_default()).into_owned();
            ensure!(bien, "{} no puede usarlo: {}", p.nombre, dicho.lines().rev().find(|l| !l.trim().is_empty()).unwrap_or("ha fallado la prueba"));
            probado = true;
        }
        Ok(probado)
    }

    fn actualizar(&mut self, n: &Nueva) -> Result<String> {
        let (yo, datos, modelos) = (&self.st.act_modelos, self.st.datos.dir().to_path_buf(), self.modelos());
        let todos = leer_origenes(&datos)?;
        ensure!(n.archivos.iter().all(|a| a.local.starts_with(&modelos) && !a.local.components().any(|c| c.as_os_str() == "..")), "un archivo no va dentro de Modelos");
        // Aparte, pero en el mismo disco: cambiarlos luego es inmediato.
        let suya = modelos.join("Descargas").join(carpeta_de(&n.repo));
        let aqui = suya.join(&n.commit);
        for e in std::fs::read_dir(&suya).into_iter().flatten().flatten().filter(|e| e.path() != aqui) {
            std::fs::remove_dir_all(e.path())?;
        }
        std::fs::create_dir_all(&aqui)?;
        let destino = |a: &Archivo| aqui.join(a.remoto.replace('/', "__"));
        let ya: u64 = n.archivos.iter().map(|a| std::fs::metadata(destino(a)).or_else(|_| std::fs::metadata(destino(a).with_extension("part"))).map_or(0, |m| m.len())).sum();
        let libre = klab_core::disco::libre(&modelos)?;
        ensure!(libre > n.bytes.saturating_sub(ya) + MARGEN, "no cabe: hay {} libres y hacen falta {}", tamano(libre), tamano(n.bytes.saturating_sub(ya) + MARGEN));
        let mut hechos = 0;
        for a in &n.archivos {
            let d = destino(a);
            if !d.is_file() {
                self.bajar(&url_hf(&n.repo, &n.commit, &a.remoto), cuentas::HF, a, &d, (hechos, n.bytes))?;
            }
            hechos += a.bytes;
        }

        let guardados = modelos.join("Anteriores").join(carpeta_de(&n.repo));
        ensure!(!guardados.exists(), "ya hay una versión anterior guardada en {}", guardados.display());
        let antes: Vec<(PathBuf, Option<PathBuf>)> = n.archivos.iter().map(|a| (a.local.clone(), a.local.is_file().then(|| guardados.join(a.local.strip_prefix(&modelos).unwrap_or(&a.local))))).collect();
        let suyos: Origenes = todos.iter().filter(|(_, o)| o.repo.as_deref() == Some(&n.repo)).map(|(k, o)| (k.clone(), o.clone())).collect();
        let anterior = Anterior {
            nombre: n.nombre.clone(),
            cuando: ahora(),
            bytes: antes.iter().filter(|(_, g)| g.is_some()).filter_map(|(l, _)| Some(std::fs::metadata(l).ok()?.len())).sum(),
            commit: n.commit.clone(),
            usan: n.usan.clone(),
            probado: false,
            archivos: antes,
            origenes: suyos,
        };
        let cerrados = self.cerrar(&n.usan)?;
        let res = (|| -> Result<bool> {
            self.paso("Cambiando los archivos")?;
            // Apuntado antes de tocar nada: si K-Lab se cierra a mitad, se puede volver.
            yo.cambiar(&datos, |g| g.anteriores.insert(n.repo.clone(), anterior.clone()))?;
            let cambiar = || -> Result<()> {
                for (a, (local, guardado)) in n.archivos.iter().zip(&anterior.archivos) {
                    if let Some(g) = guardado {
                        std::fs::create_dir_all(g.parent().unwrap_or(g))?;
                        std::fs::rename(local, g).with_context(|| format!("{} está en uso", local.display()))?;
                    }
                    std::fs::rename(destino(a), local)?;
                }
                Ok(())
            };
            match cambiar().and_then(|()| self.probar(&n.usan)) {
                Ok(p) => Ok(p),
                Err(e) => {
                    // Lo bajado vuelve a su sitio: si se repite, no hay que bajarlo otra vez.
                    for a in &n.archivos {
                        let d = destino(a);
                        if !d.exists() && a.local.is_file() {
                            let _ = std::fs::rename(&a.local, &d);
                        }
                    }
                    devolver(&anterior).context("no se ha podido volver al anterior")?;
                    quitar_vacia(&guardados);
                    quitar_vacia(&modelos.join("Anteriores"));
                    yo.cambiar(&datos, |g| g.anteriores.remove(&n.repo))?;
                    bail!("{e:#}. Se ha dejado el de antes")
                }
            }
        })();
        if let Ok(probado) = &res {
            yo.cambiar_origenes(&datos, |o| {
                for (k, x) in o.iter_mut().filter(|(_, x)| x.repo.as_deref() == Some(&n.repo) && !x.preparado) {
                    x.commit = Some(n.commit.clone());
                    if let Some(a) = n.archivos.iter().find(|a| a.local == Path::new(k)) {
                        x.sha256 = a.sha256.clone();
                    }
                }
            })?;
            yo.cambiar(&datos, |g| {
                if let Some(a) = g.anteriores.get_mut(&n.repo) {
                    a.probado = *probado;
                }
                g.nuevas.remove(&n.repo);
            })?;
            let _ = std::fs::remove_dir_all(&suya);
            quitar_vacia(&modelos.join("Descargas"));
        }
        self.arrancar(&cerrados);
        self.st.detalles.olvidar();
        Ok(if res? { "actualizado y probado".into() } else { "actualizado: falta que lo pruebes".into() })
    }

    fn volver(&mut self, repo: &str, a: &Anterior) -> Result<String> {
        let datos = self.st.datos.dir().to_path_buf();
        let cerrados = self.cerrar(&a.usan)?;
        let res = (|| -> Result<()> {
            self.paso("Recuperando el de antes")?;
            devolver(a)?;
            self.st.act_modelos.cambiar_origenes(&datos, |o| o.extend(a.origenes.clone()))?;
            self.st.act_modelos.cambiar(&datos, |g| {
                g.anteriores.remove(repo);
                // El que no ha ido bien no se vuelve a ofrecer; el siguiente, sí.
                g.descartados.insert(format!("{repo}@{}", a.commit));
            })?;
            let _ = std::fs::remove_dir_all(self.modelos().join("Anteriores").join(carpeta_de(repo)));
            quitar_vacia(&self.modelos().join("Anteriores"));
            Ok(())
        })();
        self.arrancar(&cerrados);
        self.st.detalles.olvidar();
        res.map(|()| "como estaba antes de actualizarlo".into())
    }
}

/// Pone los archivos de antes en su sitio. Vale también si el cambio se quedó a medias.
fn devolver(a: &Anterior) -> Result<()> {
    for (local, guardado) in &a.archivos {
        match guardado {
            Some(g) if g.is_file() => {
                if local.is_file() {
                    std::fs::remove_file(local).with_context(|| format!("{} está en uso", local.display()))?;
                }
                std::fs::rename(g, local)?;
            }
            // No se llegó a mover: sigue en su sitio.
            Some(_) => ensure!(local.is_file(), "falta {}", local.display()),
            None if local.is_file() => std::fs::remove_file(local)?,
            None => {}
        }
    }
    Ok(())
}

/// Quita una carpeta si dentro no queda ningún archivo.
fn quitar_vacia(dir: &Path) {
    let mut n = 0;
    recorrer(dir, &mut |_, _| n += 1);
    if n == 0 {
        let _ = std::fs::remove_dir_all(dir);
    }
}

fn escapar(s: &str) -> String {
    s.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-._~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}

/// `1,5 GB`, como en la interfaz.
fn tamano(b: u64) -> String {
    let mb = b as f64 / 1_048_576.0;
    if mb >= 1024.0 { format!("{:.1} GB", mb / 1024.0).replace('.', ",") } else { format!("{mb:.0} MB") }
}

/// Pone en marcha un trabajo con un modelo, en la misma cola que los programas.
fn trabajar(app: &AppHandle, repo: String, nombre: &str, url: &str, que: String, f: impl FnOnce(&mut Obra) -> Result<String> + Send + 'static) -> Result<()> {
    let st = app.state::<App>();
    let id = id_de(&repo);
    st.trabajos.nuevo(&id, &que)?;
    st.act_modelos.nombres.lock().unwrap().insert(repo.clone(), (nombre.into(), url.into()));
    let app = app.clone();
    std::thread::spawn(move || {
        let st = app.state::<App>();
        let _turno = st.trabajos.turno();
        let res = (|| {
            let ruta_log = actualizar::registro(st.datos.dir(), &format!("modelo-{}", carpeta_de(&repo).replace(['\\', ':'], "_")));
            std::fs::create_dir_all(ruta_log.parent().unwrap_or(Path::new(".")))?;
            let _ = std::fs::remove_file(&ruta_log);
            let log = std::fs::OpenOptions::new().create(true).append(true).open(&ruta_log)?;
            let mut o = Obra { app: &app, st: &st, id: id.clone(), log, ruta_log };
            o.decir(&format!("{que} · {}", crate::detalle::fecha()));
            let r = f(&mut o);
            o.decir(&match &r {
                Ok(m) => m.clone(),
                Err(e) => format!("ERROR: {e:#}"),
            });
            r
        })();
        st.trabajos.acabar(&id, res);
    });
    Ok(())
}

pub fn empezar(app: &AppHandle, repo: &str) -> Result<()> {
    let st = app.state::<App>();
    let n = st.act_modelos.con(st.datos.dir(), |g| {
        ensure!(!g.anteriores.contains_key(repo), "antes di si el que hay ahora funciona");
        g.nuevas.get(repo).cloned().context("ese modelo no tiene nada nuevo")
    })?;
    if let Some(m) = &n.a_mano {
        bail!("{m}");
    }
    trabajar(app, repo.into(), &n.nombre.clone(), &format!("https://huggingface.co/{repo}"), format!("Actualizar {}", n.nombre), move |o| o.actualizar(&n))
}

pub fn volver(app: &AppHandle, repo: &str) -> Result<()> {
    let st = app.state::<App>();
    let a = st.act_modelos.con(st.datos.dir(), |g| g.anteriores.get(repo).cloned()).context("no hay ninguno anterior guardado")?;
    let r = repo.to_string();
    trabajar(app, repo.into(), &a.nombre.clone(), &format!("https://huggingface.co/{repo}"), format!("Volver al {} de antes", a.nombre), move |o| o.volver(&r, &a))
}

/// El nuevo funciona: se borra el de antes.
pub fn confirmar(app: &AppHandle, repo: &str) -> Result<()> {
    let st = app.state::<App>();
    let datos = st.datos.dir();
    ensure!(!st.trabajos.en_marcha(&id_de(repo)), "se está cambiando ahora");
    ensure!(st.act_modelos.con(datos, |g| g.anteriores.contains_key(repo)), "no hay ninguno anterior guardado");
    let todos = st.raiz.raiz.join("Modelos").join("Anteriores");
    let dir = todos.join(carpeta_de(repo));
    if dir.exists() {
        std::fs::remove_dir_all(&dir).with_context(|| format!("no se pudo borrar {}", dir.display()))?;
    }
    quitar_vacia(&todos);
    st.act_modelos.cambiar(datos, |g| {
        g.anteriores.remove(repo);
    })?;
    st.trabajos.visto(&id_de(repo));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn r(oid: &str, bytes: u64) -> Remoto {
        Remoto { bytes, oid: oid.into(), sha256: None }
    }

    fn de_texto(t: &str) -> Remoto {
        let mut c = ring::digest::Context::new(&ring::digest::SHA1_FOR_LEGACY_USE_ONLY);
        c.update(format!("blob {}\0{t}", t.len()).as_bytes());
        r(&hex(c.finish().as_ref()), t.len() as u64)
    }

    fn origen(repo: &str, archivo: &str) -> Origen {
        Origen { repo: Some(repo.into()), archivo: Some(archivo.into()), commit: Some("c1".into()), ..Default::default() }
    }

    #[test]
    fn la_suma_es_la_de_git() {
        let t = tempfile::tempdir().unwrap();
        let f = t.path().join("a");
        std::fs::write(&f, "hola\n").unwrap();
        // git hash-object
        assert!(es_igual(&f, &r("5c1b14949828006ed75a3e8858957f86a2f7e2eb", 5)).unwrap());
        assert!(!es_igual(&f, &r("5c1b14949828006ed75a3e8858957f86a2f7e2ec", 5)).unwrap());
    }

    #[test]
    fn compara_un_modelo_con_su_pagina() {
        let t = tempfile::tempdir().unwrap();
        let d = t.path().join("Parakeet");
        std::fs::create_dir_all(&d).unwrap();
        for (f, x) in [("enc.onnx", "pesos"), ("config.json", "c1"), ("vocab.txt", "v1"), ("mio.json", "tocado"), ("README.md", "r1")] {
            std::fs::write(d.join(f), x).unwrap();
        }
        let suyos = [(d.join("enc.onnx"), origen("a/p", "x/enc.onnx"))];
        let viejo: Arbol = [("x/enc.onnx", de_texto("pesos")), ("x/config.json", de_texto("c1")), ("x/vocab.txt", de_texto("v1")), ("x/mio.json", de_texto("m1")), ("x/README.md", de_texto("r1"))].map(|(k, v)| (k.to_string(), v)).into();
        let mut nuevo = viejo.clone();
        let si = |_: &Path| true;
        assert!(comparar(&suyos, Some(&viejo), &nuevo, &si).unwrap().archivos.is_empty());
        // Solo el texto de su página: no es una actualización.
        nuevo.insert("x/README.md".into(), de_texto("r2"));
        assert!(comparar(&suyos, Some(&viejo), &nuevo, &si).unwrap().archivos.is_empty());
        for (k, x) in [("x/enc.onnx", "pesos2"), ("x/config.json", "c2"), ("x/mio.json", "m2"), ("x/pre.onnx", "nuevo"), ("y/otro.json", "no")] {
            nuevo.insert(k.into(), de_texto(x));
        }
        let c = comparar(&suyos, Some(&viejo), &nuevo, &si).unwrap();
        let mut l: Vec<_> = c.archivos.iter().map(|a| nombre_de(&a.local)).collect();
        l.sort();
        assert_eq!(l, ["README.md", "config.json", "enc.onnx", "pre.onnx"]);
        assert_eq!(c.avisos.len(), 1);
        // En una carpeta compartida, solo los pesos.
        assert_eq!(comparar(&suyos, Some(&viejo), &nuevo, &|_| false).unwrap().archivos.len(), 1);
        nuevo.remove("x/enc.onnx");
        assert!(comparar(&suyos, Some(&viejo), &nuevo, &si).unwrap().a_mano.is_some());
    }

    #[test]
    fn los_trozos_van_juntos() {
        let t = tempfile::tempdir().unwrap();
        let d = t.path();
        for i in 1..=2 {
            std::fs::write(d.join(format!("m-0000{i}-of-00002.gguf")), "x").unwrap();
        }
        let suyos = [(d.join("m-00001-of-00002.gguf"), origen("a/m", "m-00001-of-00002.gguf"))];
        let viejo: Arbol = [("m-00001-of-00002.gguf".to_string(), r("a", 1)), ("m-00002-of-00002.gguf".to_string(), r("b", 1))].into();
        let mut nuevo = viejo.clone();
        nuevo.insert("m-00002-of-00002.gguf".into(), r("z", 9));
        let c = comparar(&suyos, Some(&viejo), &nuevo, &|_| false).unwrap();
        assert_eq!(c.archivos.iter().map(|a| nombre_de(&a.local)).collect::<Vec<_>>(), ["m-00002-of-00002.gguf"]);
    }

    #[test]
    fn devuelve_los_de_antes_aunque_se_corte() {
        let t = tempfile::tempdir().unwrap();
        let p = |n: &str| t.path().join(n);
        // a: ya cambiado; b: aún sin mover; c: no existía.
        for (f, x) in [("a", "nuevo"), ("g_a", "viejo"), ("b", "viejo"), ("c", "nuevo")] {
            std::fs::write(p(f), x).unwrap();
        }
        let a = Anterior { nombre: "x".into(), cuando: 0.0, bytes: 0, commit: "c".into(), usan: vec![], probado: false, archivos: vec![(p("a"), Some(p("g_a"))), (p("b"), Some(p("g_b"))), (p("c"), None)], origenes: Origenes::new() };
        devolver(&a).unwrap();
        assert_eq!(std::fs::read_to_string(p("a")).unwrap(), "viejo");
        assert_eq!(std::fs::read_to_string(p("b")).unwrap(), "viejo");
        assert!(!p("c").exists() && !p("g_a").exists());
    }

    #[test]
    fn reconoce_al_que_sustituye() {
        for (a, b) in [
            ("istupakov/parakeet-tdt-0.6b-v3-onnx", "istupakov/parakeet-tdt-0.6b-v4-onnx"),
            ("unsloth/Qwen4-35B-A3B-GGUF", "Qwen/Qwen4.5-32B-A4B"),
            ("Comfy-Org/Qwen-Image-2.1", "Comfy-Org/Qwen-Image-2.2_ComfyUI"),
            ("Ekam/Libra-TTS", "Ekam/Libra-TTS-2"),
            ("ACE-Music/ACE-Music-V1-Flash", "ACE-Music/ACE-Music-V1.5-Flash"),
            ("Comfy-Org/MiniMax-H3", "Comfy-Org/MiniMax-H4"),
        ] {
            assert!(sustituye(a, b), "{a} → {b}");
            assert!(!sustituye(b, a), "{b} → {a}");
        }
        for (a, b) in [
            ("unsloth/Qwen3.5-4B-GGUF", "unsloth/Qwen4-35B-A3B-GGUF"),
            ("a/Qwen3.5-4B-abliterated", "a/Qwen4-4B"),
            ("Comfy-Org/Krea-2", "Comfy-Org/Krea-2.0"),
            ("a/X-2.1", "a/X-2.1-GGUF"),
        ] {
            assert!(!sustituye(a, b), "{a} → {b}");
        }
    }

    #[test]
    fn civitai_solo_para_el_mismo_modelo_base() {
        let o = Origen { civitai: Some(1), version: Some(10), ..Default::default() };
        let v = |base: &str| json!({ "name": "L", "modelVersions": [{ "id": 11, "name": "v2", "baseModel": base, "publishedAt": "2026-02-01" }, { "id": 10, "name": "v1", "baseModel": "Klein", "publishedAt": "2026-01-01" }] });
        assert_eq!(de_civitai("C:\\l\\Lora.safetensors", &o, &v("Klein")).unwrap().nuevo, "L v2");
        assert!(de_civitai("C:\\l\\Lora.safetensors", &o, &v("Krea 2")).is_none());
    }

    #[test]
    fn se_llama_como_su_carpeta_si_es_suya() {
        let o: Origenes = [
            ("E:\\M\\Voz\\Parakeet v3\\e.onnx", origen("i/parakeet-onnx", "e.onnx")),
            ("E:\\M\\Texto\\Traductores\\a.gguf", origen("t/Hy-MT2", "a.gguf")),
            ("E:\\M\\Texto\\Traductores\\b.gguf", origen("p/plamo", "b.gguf")),
        ]
        .map(|(k, v)| (k.to_string(), v))
        .into();
        assert_eq!(nombrar("i/parakeet-onnx", &o), "Parakeet v3");
        assert_eq!(nombrar("t/Hy-MT2", &o), "Hy-MT2");
    }
}
