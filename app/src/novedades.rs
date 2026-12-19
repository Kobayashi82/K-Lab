//! Si hay versiones nuevas de los programas, de los nodos de ComfyUI y de los paquetes de Python. Solo pregunta: no baja
//! ni cambia nada (eso, en `actualizar.rs`). Se mira un rato después de arrancar y luego dos veces al día, o al
//! pedirlo, y se guarda en `datos\novedades.json`.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use anyhow::{Context, Result, bail, ensure};
use klab_core::{
    Programa, Raiz, dependencias,
    manifiesto::{Novedades as Fuente, Version},
    version,
};
use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tauri::{AppHandle, Manager};

const CADA_S: f64 = 12.0 * 3600.0;
const REPETIR_S: f64 = 3600.0;
/// Las notas que se guardan de cada novedad, como mucho.
const MAX_CAMBIOS: usize = 40;
/// A partir de cuántos commits un nodo da un salto grande (cambio de versión mayor, de dueño...).
const SALTO: u64 = 200;

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Cambio {
    pub titulo: String,
    #[serde(default)]
    pub texto: String,
    pub fecha: String,
    pub url: String,
}

/// Un programa o un nodo, con lo que hay nuevo.
#[derive(Clone, Default, Serialize, Deserialize)]
pub struct Novedad {
    /// De un nodo: su carpeta. Del programa, vacío.
    pub nombre: String,
    pub instalada: String,
    pub ultima: String,
    pub hay: bool,
    /// Si merece un aviso: algunos sacan versiones a diario y solo se avisa cuando la espera pasa de unos días.
    pub avisar: bool,
    pub fecha: Option<String>,
    /// Lo que hay que bajar, si se sabe.
    pub bytes: Option<u64>,
    pub cambios: Vec<Cambio>,
    pub url: Option<String>,
    pub aviso: Option<String>,
    /// Un nodo con muchísimos cambios de golpe: no entra en «actualizar todos».
    #[serde(default)]
    pub grande: bool,
    /// De un repo: `<commit de aquí>..<commit de su origen>`. Si no cambia, no hace falta volver a preguntar a GitHub.
    #[serde(default)]
    pub huella: Option<String>,
    pub error: Option<String>,
    /// Desde cuándo no se puede comprobar (segundos Unix).
    #[serde(default)]
    pub error_desde: Option<f64>,
}

/// Un fallo de la conexión o de la web, que se arregla solo, y no de que la dirección ya no valga.
pub fn pasajero(error: &str) -> bool {
    const SON: &[&str] = &["no se pudo preguntar", "no deja hacer más consultas", "ha respondido 5", "ha respondido 429", "unable to access", "Could not resolve", "timed out", "Connection", "ha tardado"];
    SON.iter().any(|x| error.contains(x))
}

/// Los fallos pasajeros no se enseñan hasta que duran esto.
const FALLO_LARGO_S: f64 = 24.0 * 3600.0;

/// Por qué no se puede comprobar algo.
#[derive(Clone, Serialize)]
pub struct Fallo {
    /// El nodo, o vacío si es el programa.
    pub nodo: String,
    pub motivo: String,
    pub desde: f64,
    /// Si merece salir en el Resumen: la dirección no vale, o lleva más de un día fallando.
    pub avisar: bool,
}

impl Novedad {
    fn fallo(&self) -> Option<Fallo> {
        let motivo = self.error.clone()?;
        let desde = self.error_desde.unwrap_or_else(ahora);
        Some(Fallo { nodo: self.nombre.clone(), avisar: !pasajero(&motivo) || ahora() - desde > FALLO_LARGO_S, motivo, desde })
    }
}

impl DeUnPrograma {
    pub fn fallos(&self) -> Vec<Fallo> {
        self.programa.iter().chain(&self.nodos).filter_map(Novedad::fallo).collect()
    }
}

#[derive(Clone, Serialize, Deserialize)]
pub struct PaqueteViejo {
    /// El entorno, relativo a la carpeta del programa.
    pub entorno: String,
    pub nombre: String,
    pub instalada: String,
    pub ultima: String,
    /// Por qué no se puede subir suelto (quién lo fija). Vacío: se puede.
    pub retenido: Vec<String>,
}

#[derive(Clone, Default, Serialize, Deserialize)]
pub struct DeUnPrograma {
    /// Segundos Unix.
    pub cuando: f64,
    pub programa: Option<Novedad>,
    pub nodos: Vec<Novedad>,
    pub paquetes: Vec<PaqueteViejo>,
    /// Lo que piden sus `requirements.txt` (el suyo y los de sus nodos) y no está, o está en una versión que no vale.
    #[serde(default)]
    pub faltan: Vec<String>,
    /// Si no se han podido mirar los paquetes: lo de arriba es lo de la última vez.
    #[serde(default)]
    pub paquetes_error: Option<String>,
}

/// Qué se mira de un programa.
#[derive(PartialEq)]
pub enum Que {
    Todo,
    /// Él y sus paquetes.
    Programa,
    Nodos(Vec<String>),
    Paquetes,
}

#[derive(Default)]
pub struct Novedades {
    todas: Mutex<Option<BTreeMap<String, DeUnPrograma>>>,
    /// Los programas que se están mirando ahora.
    mirando: Mutex<Vec<String>>,
}

pub fn ahora() -> f64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64())
}

// ---------- Versiones y fechas ----------

/// Los números de una versión: `v0.49.0+28` → `[0, 49, 0]`, `prism-b12368-cefef7c` → `[12368]`.
fn numeros(v: &str) -> Vec<u64> {
    static RE: std::sync::LazyLock<Regex> = std::sync::LazyLock::new(|| Regex::new(r"\d+(?:\.\d+)*").unwrap());
    RE.find(v).map(|m| m.as_str().split('.').filter_map(|n| n.parse().ok()).collect()).unwrap_or_default()
}

fn mayor(a: &str, b: &str) -> bool {
    let (mut a, mut b) = (numeros(a), numeros(b));
    let n = a.len().max(b.len());
    a.resize(n, 0);
    b.resize(n, 0);
    a > b
}

/// Segundos Unix de una fecha ISO (`2026-12-18T22:00:33Z`); la hora no importa aquí.
pub fn dia(iso: &str) -> Option<f64> {
    let mut p = iso.get(..10)?.split('-').map(|x| x.parse::<i64>().ok());
    let (a, m, d) = (p.next()??, p.next()??, p.next()??);
    // Días desde 1970 (algoritmo «days from civil»).
    let a = if m <= 2 { a - 1 } else { a };
    let era = a.div_euclid(400);
    let ya = a - era * 400;
    let da = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    Some((era * 146097 + ya * 365 + ya / 4 - ya / 100 + da - 719468) as f64 * 86400.0)
}

/// Si la más antigua de las que faltan ya tiene `calma` días. Sin fecha, se avisa.
fn toca_avisar(cambios: &[Cambio], calma: u32) -> bool {
    calma == 0 || cambios.last().and_then(|c| dia(&c.fecha)).is_none_or(|t| ahora() - t >= f64::from(calma) * 86400.0)
}

// ---------- Internet ----------

pub fn agente(segundos: u64) -> ureq::Agent {
    ureq::Agent::config_builder().timeout_global(Some(Duration::from_secs(segundos))).user_agent("K-Lab").http_status_as_error(false).redirect_auth_headers(ureq::config::RedirectAuthHeaders::SameHost).build().into()
}

/// Una página o una API. Si hay una cuenta de esa web, se entra con ella; si la web la rechaza, sin ella.
pub fn texto(url: &str) -> Result<String> {
    let pedir = |clave: Option<&str>| {
        let mut q = agente(30).get(url);
        if let Some(c) = clave {
            q = q.header("Authorization", format!("Bearer {c}"));
        }
        q.call().with_context(|| format!("no se pudo preguntar a {}", url.split('/').nth(2).unwrap_or(url)))
    };
    let cuenta = crate::cuentas::para(url);
    let mut r = pedir(cuenta.as_ref().map(|c| c.1.as_str()))?;
    if let (401, Some((id, _))) = (r.status().as_u16(), &cuenta) {
        // Hugging Face responde 401 también a lo que no existe: solo es la clave si sin ella se puede.
        r = pedir(None)?;
        if r.status().is_success() {
            crate::cuentas::rechazada(id);
        }
    }
    match r.status().as_u16() {
        200 => Ok(r.body_mut().with_config().limit(40 * 1024 * 1024).read_to_string()?),
        403 | 429 if url.contains("api.github.com") => bail!("GitHub no deja hacer más consultas por ahora: prueba dentro de una hora"),
        404 => bail!("no existe {url}"),
        s => bail!("{} ha respondido {s}", url.split('/').nth(2).unwrap_or(url)),
    }
}

pub fn json_de(url: &str) -> Result<Value> {
    serde_json::from_str(&texto(url)?).with_context(|| format!("no se entiende lo que responde {url}"))
}

fn cadena(v: &Value, ruta: &str) -> String {
    v.pointer(ruta).and_then(Value::as_str).unwrap_or_default().to_string()
}

/// `autor/repo` de una dirección de GitHub.
fn repo_de(url: &str) -> Option<String> {
    let r = url.trim_end_matches('/').trim_end_matches(".git").split_once("github.com")?.1.trim_start_matches(['/', ':']);
    let mut p = r.split('/');
    Some(format!("{}/{}", p.next()?, p.next()?)).filter(|x| x.len() > 2)
}

fn cambio_de(release: &Value) -> Cambio {
    static ETIQUETA: std::sync::LazyLock<Regex> = std::sync::LazyLock::new(|| Regex::new(r"<[^>\n]+>").unwrap());
    let t = ETIQUETA.replace_all(&cadena(release, "/body"), "").replace("\r\n", "\n").trim().chars().take(4000).collect();
    let nombre = cadena(release, "/name");
    let etiqueta = cadena(release, "/tag_name");
    Cambio { titulo: if nombre.is_empty() { etiqueta } else { nombre }, texto: t, fecha: cadena(release, "/published_at"), url: cadena(release, "/html_url") }
}

/// La última release con todos los `archivos` (expresiones regulares) y las notas de las que hay entre medias.
fn github(repo: &str, archivos: &[String], previas: bool, instalada: &str) -> Result<Novedad> {
    let v = json_de(&format!("https://api.github.com/repos/{repo}/releases?per_page=50"))?;
    let filtros = archivos.iter().map(|a| Regex::new(a)).collect::<Result<Vec<_>, _>>().context("un patrón de «archivos» no es válido")?;
    let vale: Vec<&Value> = v.as_array().context("GitHub no da una lista")?.iter().filter(|r| r["draft"] != true && (previas || r["prerelease"] != true)).collect();
    // Lo que pesa cada archivo pedido; `None` si falta alguno (aún se está publicando).
    let pesos = |r: &Value| -> Option<u64> {
        filtros.iter().map(|f| r["assets"].as_array()?.iter().find(|a| a["name"].as_str().is_some_and(|n| f.is_match(n)))?["size"].as_u64()).sum()
    };
    let (ultima, bytes) = vale.iter().find_map(|r| Some((*r, pesos(r)?))).context("no hay ninguna versión publicada con sus archivos")?;
    let etiqueta = cadena(ultima, "/tag_name");
    let hay = mayor(&etiqueta, instalada);
    let cambios = vale.iter().filter(|r| hay && mayor(r["tag_name"].as_str().unwrap_or(""), instalada) && !mayor(r["tag_name"].as_str().unwrap_or(""), &etiqueta)).map(|r| cambio_de(r)).collect();
    Ok(Novedad { ultima: etiqueta, hay, fecha: Some(cadena(ultima, "/published_at")), bytes: (!filtros.is_empty()).then_some(bytes), cambios, url: Some(cadena(ultima, "/html_url")), ..Default::default() })
}

/// Los commits que le faltan a un repo (sin `git fetch`: no lo toca). Primero se le pregunta a git, que no tiene límite;
/// a la API de GitHub (60 consultas por hora), solo por los que han cambiado desde la última vez.
fn commits(carpeta: &Path, previa: Option<&Novedad>) -> Result<Novedad> {
    let g = |args: &[&str]| -> Result<String> {
        let (bien, s) = version::salida(Path::new("git"), args, carpeta)?;
        ensure!(bien || !s.contains("Repository not found"), "su repositorio de GitHub ya no existe o es privado");
        ensure!(bien, "git: {}", s.lines().next().unwrap_or("falló"));
        Ok(s)
    };
    let sha = g(&["rev-parse", "HEAD"])?;
    let origen = g(&["remote", "get-url", "origin"])?;
    let repo = repo_de(&origen).context("su origen no está en GitHub")?;
    let rama = g(&["branch", "--show-current"]).ok().filter(|r| !r.is_empty()).unwrap_or_else(|| "HEAD".into());
    let instalada: String = sha.chars().take(7).collect();
    let url = Some(format!("https://github.com/{repo}/compare/{sha}...{rama}"));
    let referencia = if rama == "HEAD" { rama.clone() } else { format!("refs/heads/{rama}") };
    // Sin el gestor de credenciales: si el repo ya no existe, abriría una ventana para pedir la cuenta.
    let remota = g(&["-c", "credential.helper=", "-c", "core.askPass=", "ls-remote", "origin", &referencia])?;
    let remota = remota.lines().find(|l| l.ends_with(&referencia)).and_then(|l| l.split_whitespace().next()).with_context(|| format!("su origen no tiene la rama {rama}"))?.to_string();
    let huella = Some(format!("{sha}..{remota}"));
    if remota == sha || g(&["merge-base", "--is-ancestor", &remota, "HEAD"]).is_ok() {
        return Ok(Novedad { instalada, url, huella, ..Default::default() });
    }
    if let Some(p) = previa.filter(|p| p.huella == huella && p.error.is_none()) {
        return Ok(p.clone());
    }
    let v = match json_de(&format!("https://api.github.com/repos/{repo}/compare/{sha}...{rama}")) {
        Ok(v) => v,
        // Hay algo nuevo, pero no se sabe cuánto: no se actualiza en grupo. Sin huella, se vuelve a preguntar.
        Err(e) => return Ok(Novedad { instalada, ultima: remota.chars().take(7).collect(), hay: true, grande: true, aviso: Some(format!("No se sabe cuánto cambia: {e:#}")), url, ..Default::default() }),
    };
    let n = v["ahead_by"].as_u64().unwrap_or(0);
    let mut cambios: Vec<Cambio> = v["commits"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|c| {
            let m = cadena(c, "/commit/message");
            let (titulo, texto) = m.split_once('\n').unwrap_or((&m, ""));
            Cambio { titulo: titulo.into(), texto: texto.trim().chars().take(1500).collect(), fecha: cadena(c, "/commit/committer/date"), url: cadena(c, "/html_url") }
        })
        .collect();
    cambios.reverse();
    let corta = v["commits"].as_array().and_then(|c| c.last()).map(|c| cadena(c, "/sha").chars().take(7).collect::<String>()).unwrap_or_default();
    Ok(Novedad {
        instalada,
        huella,
        ultima: if n == 0 { String::new() } else { format!("{corta} ({n} {})", if n == 1 { "cambio" } else { "cambios" }) },
        hay: n > 0,
        grande: n >= SALTO,
        aviso: (n >= SALTO).then(|| format!("Son {n} cambios de golpe: mira antes su página, puede funcionar de otra manera")),
        fecha: cambios.first().map(|c| c.fecha.clone()),
        url,
        cambios,
        ..Default::default()
    })
}

fn pypi(paquete: &str, repo: &Option<String>, instalada: &str) -> Result<Novedad> {
    let v = json_de(&format!("https://pypi.org/pypi/{paquete}/json"))?;
    let ultima = cadena(&v, "/info/version");
    let rueda = v["urls"].as_array().into_iter().flatten().find(|u| u["packagetype"] == "bdist_wheel");
    let hay = mayor(&ultima, instalada);
    // Las notas son un extra: sin ellas, la novedad vale igual.
    let cambios = match repo {
        Some(r) if hay => github(r, &[], false, instalada).map(|n| n.cambios).unwrap_or_default(),
        _ => Vec::new(),
    };
    Ok(Novedad { hay, fecha: rueda.map(|u| cadena(u, "/upload_time_iso_8601")), bytes: rueda.and_then(|u| u["size"].as_u64()), url: Some(format!("https://pypi.org/project/{paquete}/{ultima}/")), ultima, cambios, ..Default::default() })
}

/// Strata: lo dice su propio actualizador (`--check`, que solo lee). Son tres piezas: control, motor y formas.
fn strata(p: &Programa, r: &Raiz) -> Result<Novedad> {
    let carpeta = p.carpeta(r);
    let actual = carpeta.join("terminal").join("current");
    let s = std::process::Command::new(actual.join("python").join("python.exe"))
        .arg(actual.join("strata.py"))
        .args(["update", "--check", "--json"])
        .env("STRATA_DATA_DIR", &carpeta)
        .env("STRATA_COMPONENTS_DIR", carpeta.join("components"))
        .env("PYTHONUTF8", "1")
        .env("PYTHONNOUSERSITE", "1")
        .stdin(std::process::Stdio::null())
        .current_dir(&carpeta)
        .creation_flags(0x0800_0000)
        .output()
        .context("no se pudo ejecutar Strata")?;
    let v: Value = serde_json::from_slice(&s.stdout).context("Strata no ha podido mirar si hay versiones nuevas")?;
    let mut piezas = vec![("Control", &v["control"]), ("Motor", &v["engine"])];
    piezas.extend(v["shape_engines"].as_array().into_iter().flatten().map(|x| ("Motor de Qwen4", x)));
    let dicho = |x: &Value| x.as_str().map(str::to_string).or_else(|| x["version"].as_str().map(str::to_string)).unwrap_or_else(|| "?".into());
    let nuevas: Vec<_> = piezas.iter().filter(|(_, x)| x["status"] == "available").collect();
    Ok(Novedad {
        instalada: dicho(&v["control"]["installed"]),
        ultima: nuevas.first().map(|(_, x)| dicho(&x["offered"])).unwrap_or_default(),
        hay: !nuevas.is_empty(),
        fecha: Some(cadena(&v, "/feed/generated_at")),
        bytes: Some(nuevas.iter().filter_map(|(_, x)| x["download_bytes"].as_u64()).sum()),
        cambios: nuevas.iter().map(|(n, x)| Cambio { titulo: format!("{n}: {} → {}", dicho(&x["installed"]), dicho(&x["offered"])), fecha: cadena(&v, "/feed/generated_at"), ..Default::default() }).collect(),
        url: Some("https://github.com/Niko1221/Strata/releases".into()),
        ..Default::default()
    })
}

use std::os::windows::process::CommandExt;

fn programa(p: &Programa, r: &Raiz, instalada: &str, previa: Option<&Novedad>) -> Option<Novedad> {
    let (res, calma) = match p.novedades.as_ref()? {
        Fuente::Github { repo, archivos, previas, calma } => (github(repo, archivos, *previas, instalada), *calma),
        Fuente::Commits { calma } => {
            let ruta = match &p.version {
                Some(Version::Git { ruta }) => ruta.as_str(),
                _ => "",
            };
            (commits(&p.carpeta(r).join(ruta), previa), *calma)
        }
        Fuente::Pypi { paquete, repo } => (pypi(paquete, repo, instalada), 0),
        Fuente::Texto { url, patron, repo, archivos } => (
            (|| {
                let t = texto(url)?;
                let etiqueta = Regex::new(patron).ok().and_then(|re| Some(re.captures(&t)?.get(1)?.as_str().to_string())).with_context(|| format!("no se encuentra la versión en {url}"))?;
                let hay = mayor(&etiqueta, instalada);
                let (mut bytes, mut cambios, mut fecha) = (None, vec![], None);
                let mut pagina = format!("https://github.com/{repo}/commits");
                // El tamaño y las notas, de esa misma release.
                if hay && let Ok(v) = json_de(&format!("https://api.github.com/repos/{repo}/releases/tags/{etiqueta}")) {
                    let f: Vec<Regex> = archivos.iter().filter_map(|a| Regex::new(a).ok()).collect();
                    bytes = Some(v["assets"].as_array().into_iter().flatten().filter(|a| f.iter().any(|f| f.is_match(a["name"].as_str().unwrap_or("")))).filter_map(|a| a["size"].as_u64()).sum());
                    fecha = Some(cadena(&v, "/published_at"));
                    cambios.push(cambio_de(&v));
                    pagina = format!("https://github.com/{repo}/releases/tag/{etiqueta}");
                }
                Ok(Novedad { hay, bytes, cambios, fecha, url: Some(pagina), ultima: etiqueta, ..Default::default() })
            })(),
            0,
        ),
        Fuente::Strata => (strata(p, r), 0),
    };
    Some(match res {
        Ok(mut n) => {
            n.avisar = n.hay && !(n.grande && n.cambios.is_empty()) && toca_avisar(&n.cambios, calma);
            n.cambios.truncate(MAX_CAMBIOS);
            if n.instalada.is_empty() || !matches!(p.novedades, Some(Fuente::Commits { .. })) {
                n.instalada = instalada.to_string();
            }
            n
        }
        Err(e) => con_error(previa, instalada, &e),
    })
}

/// Si no se ha podido mirar, sigue valiendo lo que se vio la última vez (de esa misma versión instalada).
fn con_error(previa: Option<&Novedad>, instalada: &str, e: &anyhow::Error) -> Novedad {
    let error_desde = previa.filter(|p| p.error.is_some()).and_then(|p| p.error_desde).or_else(|| Some(ahora()));
    let previa = previa.filter(|x| instalada.is_empty() || x.instalada == instalada);
    Novedad { error: Some(format!("{e:#}")), error_desde, ..previa.cloned().unwrap_or_else(|| Novedad { instalada: instalada.into(), ..Default::default() }) }
}

// ---------- Nodos de ComfyUI ----------

/// Cómo se instaló un nodo: con git o desde el registro de ComfyUI (nombre y versión en su `pyproject.toml`).
pub enum Nodo {
    Git,
    Registro { id: String, version: String },
}

pub fn nodo(carpeta: &Path) -> Option<Nodo> {
    if carpeta.join(".git").exists() {
        return Some(Nodo::Git);
    }
    // `.tracking` lo deja el gestor: la lista de archivos de lo que bajó del registro. Sin él, se puso a mano.
    if !carpeta.join(".tracking").is_file() {
        return None;
    }
    let t: toml::Table = std::fs::read_to_string(carpeta.join("pyproject.toml")).ok()?.parse().ok()?;
    let p = t.get("project")?;
    Some(Nodo::Registro { id: p.get("name")?.as_str()?.into(), version: p.get("version")?.as_str()?.into() })
}

/// Las carpetas de los nodos de un programa.
pub fn carpetas_nodos(p: &Programa, r: &Raiz) -> Vec<PathBuf> {
    let Some(n) = &p.nodos else { return Vec::new() };
    let mut v: Vec<PathBuf> = std::fs::read_dir(p.carpeta(r).join(n)).into_iter().flatten().flatten().map(|e| e.path()).filter(|d| d.is_dir()).collect();
    v.sort();
    v
}

pub const REGISTRO: &str = "https://api.comfy.org/nodes";

/// Lo que busca el análisis automático del registro, dicho en claro.
const MARCAS: &[(&str, &str)] = &[
    ("rce-remote-code", "ejecutar código que le llegue de fuera"),
    ("code-execution", "ejecutar código"),
    ("any-code-execute", "ejecutar otros programas"),
    ("command-injection", "ejecutar órdenes del sistema"),
    ("code-install", "instalar cosas"),
    ("arbitrary-file-launch", "abrir archivos del PC"),
    ("arbitrary-file-write", "escribir en cualquier carpeta"),
    ("arbitrary-file-read", "leer cualquier archivo"),
    ("path-traversal", "salirse de su carpeta"),
    ("credential-exfiltration", "enviar claves fuera"),
    ("information-disclosure", "enseñar datos del PC"),
    ("ssrf", "conectarse a la dirección que le digan"),
    ("any-network-requests", "conectarse a internet"),
    ("cross-site-scripting", "meter código en la página"),
];

/// Por qué ha marcado el registro una versión, y si la instalada también lo está.
fn por_que_marcada(versiones: &Value, ultima: &str, instalada: &str) -> String {
    static POLITICA: std::sync::LazyLock<Regex> = std::sync::LazyLock::new(|| Regex::new(r"policy-v[\d.]+: ([a-z, -]+)").unwrap());
    let de = |v: &str| versiones.as_array().into_iter().flatten().find(|x| x["version"] == v);
    let motivo = de(ultima).map(|x| cadena(x, "/status_reason")).unwrap_or_default();
    let dicho = POLITICA.captures(&motivo).map_or(motivo.as_str(), |c| c.get(1).map_or("", |m| m.as_str()));
    let puede: Vec<&str> = MARCAS.iter().filter(|(m, _)| dicho.contains(m)).map(|(_, t)| *t).collect();
    let que = if puede.is_empty() { "ha visto algo que revisar".to_string() } else { format!("cree que puede {}", puede.join(", ")) };
    let cola = match de(instalada).map(|x| cadena(x, "/status")).as_deref() {
        Some("NodeVersionStatusFlagged") => ". La que tienes también está marcada",
        Some("NodeVersionStatusActive") => ". La que tienes no lo está",
        _ => "",
    };
    format!("El análisis automático del registro de ComfyUI {que}{cola}")
}

fn de_nodo(carpeta: &Path, previas: &[Novedad]) -> Option<Novedad> {
    let nombre = carpeta.file_name()?.to_string_lossy().into_owned();
    let previa = previas.iter().find(|x| x.nombre == nombre);
    let (res, instalada) = match nodo(carpeta)? {
        Nodo::Git => (commits(carpeta, previa), String::new()),
        Nodo::Registro { id, version } => (
            json_de(&format!("{REGISTRO}/{id}")).map(|v| {
                let u = &v["latest_version"];
                let ultima = cadena(u, "/version");
                let marcado = cadena(u, "/status") == "NodeVersionStatusFlagged";
                let hay = mayor(&ultima, &version);
                Novedad {
                    hay,
                    fecha: Some(cadena(u, "/createdAt")),
                    url: Some(cadena(&v, "/repository")).filter(|x| !x.is_empty()),
                    cambios: Some(cadena(u, "/changelog")).filter(|c| !c.is_empty()).map(|c| Cambio { titulo: ultima.clone(), texto: c, fecha: cadena(u, "/createdAt"), ..Default::default() }).into_iter().collect(),
                    aviso: (marcado && hay).then(|| por_que_marcada(&json_de(&format!("{REGISTRO}/{id}/versions?include_status_reason=true")).unwrap_or_default(), &ultima, &version)),
                    ultima,
                    ..Default::default()
                }
            }),
            version,
        ),
    };
    let mut n = res.unwrap_or_else(|e| con_error(previa, &instalada, &e));
    n.nombre = nombre;
    if n.instalada.is_empty() {
        n.instalada = instalada;
    }
    n.avisar = n.hay;
    n.cambios.truncate(MAX_CAMBIOS);
    Some(n)
}

// ---------- Paquetes de Python ----------

/// Se ejecuta con el Python del propio entorno: quién pide una versión de cada paquete en la que no cabe la
/// nueva, y lo que piden los `requirements.txt` y no está.
const RETENIDOS: &str = r#"
import sys, json, re, os
from importlib.metadata import distributions
try:
    from packaging.requirements import Requirement
except ImportError:
    from pip._vendor.packaging.requirements import Requirement
q = json.load(open(sys.argv[1], encoding='utf-8'))
normal = lambda s: re.sub(r'[-_.]+', '-', s).lower()
out = {k: [] for k in q['paquetes']}
faltan = []
hay = {normal(d.metadata['Name']): d.version for d in distributions() if d.metadata['Name']}
# Los que traen el mismo módulo con otro nombre: con uno basta.
IGUALES = [{'onnxruntime', 'onnxruntime-gpu', 'onnxruntime-directml'}, {'opencv-python', 'opencv-python-headless', 'opencv-contrib-python', 'opencv-contrib-python-headless'}]
def comprobar(quien, lineas):
    for l in lineas:
        l = l.split(' #')[0].strip()
        if not l or l[0] in '#-':
            continue
        try:
            r = Requirement(l)
            if r.marker and not r.marker.evaluate({'extra': ''}):
                continue
        except Exception:
            continue
        n = normal(r.name)
        v = hay.get(n) or next((hay[x] for g in IGUALES if n in g for x in sorted(g) if x in hay), None)
        if v is None and n in q['opcionales']:
            continue
        if v is None:
            faltan.append(f'{quien} pide {r.name} y no está')
        elif r.specifier and not r.specifier.contains(v, prereleases=True):
            faltan.append(f'{quien} pide {r.name} {r.specifier} y está la {v}')
def mirar(quien, lineas):
    for l in lineas:
        l = l.split(' #')[0].strip()
        if not l or l[0] in '#-':
            continue
        try:
            r = Requirement(l)
            if normal(r.name) not in out or (r.marker and not r.marker.evaluate({'extra': ''})):
                continue
        except Exception:
            continue
        k = normal(r.name)
        if r.specifier and not r.specifier.contains(q['paquetes'][k], prereleases=True):
            t = f'{quien} pide {r.specifier}'
            if t not in out[k]:
                out[k].append(t)
for d in distributions():
    mirar(d.metadata['Name'] or '?', d.requires or [])
for f in q['requisitos']:
    quien, lineas = os.path.basename(os.path.dirname(f)), open(f, encoding='utf-8-sig', errors='replace').read().splitlines()
    mirar(quien, lineas)
    comprobar(quien, lineas)
print(json.dumps({'retenidos': out, 'faltan': faltan}))
"#;

pub fn python_de(entorno: &Path) -> PathBuf {
    let v = entorno.join("Scripts").join("python.exe");
    if v.is_file() { v } else { entorno.join("python.exe") }
}

/// Los `requirements.txt` que cuentan además de lo que piden los paquetes: el del programa y los de sus nodos.
fn requisitos(p: &Programa, r: &Raiz) -> Vec<PathBuf> {
    let base = p.carpeta(r);
    p.requisitos.iter().map(|x| base.join(x)).chain(carpetas_nodos(p, r).into_iter().map(|d| d.join("requirements.txt"))).filter(|f| f.is_file()).collect()
}

/// Los que tienen versión más nueva, y los que faltan.
fn paquetes(p: &Programa, r: &Raiz) -> Result<(Vec<PaqueteViejo>, Vec<String>)> {
    let base = p.carpeta(r);
    let (mut v, mut faltan) = (Vec::new(), Vec::new());
    for dir in dependencias::carpetas(p, r) {
        let o = std::process::Command::new("uv")
            .args(["pip", "list", "--outdated", "--format", "json", "--color", "never", "--python"])
            .arg(&dir)
            .stdin(std::process::Stdio::null())
            .creation_flags(0x0800_0000)
            .output()
            .context("hace falta uv para mirar los paquetes")?;
        ensure!(o.status.success(), "uv: {}", String::from_utf8_lossy(&o.stderr).lines().last().unwrap_or("falló"));
        let viejos: Vec<Value> = serde_json::from_slice(&o.stdout).context("no se entiende lo que dice uv")?;
        let nuevas: BTreeMap<String, String> = viejos.iter().map(|x| (dependencias::normal(&cadena(x, "/name")), cadena(x, "/latest_version"))).collect();
        let mut quien: BTreeMap<String, Vec<String>> = BTreeMap::new();
        if p.paquetes_sueltos {
            let tmp = std::env::temp_dir().join(format!("klab-paquetes-{}-{}.json", p.id, std::process::id()));
            std::fs::write(&tmp, serde_json::to_vec(&json!({ "paquetes": nuevas, "requisitos": requisitos(p, r), "opcionales": p.opcionales }))?)?;
            let s = std::process::Command::new(python_de(&dir)).args(["-I", "-X", "utf8", "-c", RETENIDOS]).arg(&tmp).creation_flags(0x0800_0000).output();
            let _ = std::fs::remove_file(&tmp);
            let s = s?;
            #[derive(Deserialize)]
            struct Dicho {
                retenidos: BTreeMap<String, Vec<String>>,
                faltan: Vec<String>,
            }
            let d: Dicho = serde_json::from_slice(&s.stdout).with_context(|| format!("no se pudo ver quién fija los paquetes: {}", String::from_utf8_lossy(&s.stderr).lines().last().unwrap_or("")))?;
            quien = d.retenidos;
            faltan.extend(d.faltan);
        }
        let entorno = dir.strip_prefix(&base).unwrap_or(&dir).display().to_string();
        for x in &viejos {
            let nombre = dependencias::normal(&cadena(x, "/name"));
            let retenido = if !p.paquetes_sueltos {
                vec![format!("las versiones las elige {}", p.nombre)]
            } else if p.fijados.contains(&nombre) {
                vec!["va a juego con PyTorch y CUDA: se cambia a mano".into()]
            } else {
                quien.remove(&nombre).unwrap_or_default()
            };
            v.push(PaqueteViejo { entorno: entorno.clone(), instalada: cadena(x, "/version"), ultima: nuevas[&nombre].clone(), nombre, retenido });
        }
    }
    v.sort_by(|a, b| (&a.entorno, !a.retenido.is_empty(), &a.nombre).cmp(&(&b.entorno, !b.retenido.is_empty(), &b.nombre)));
    Ok((v, faltan))
}

// ---------- Guardar y repetir ----------

impl Novedades {
    fn con<T>(&self, datos: &Path, f: impl FnOnce(&mut BTreeMap<String, DeUnPrograma>) -> T) -> T {
        let mut t = self.todas.lock().unwrap();
        f(t.get_or_insert_with(|| std::fs::read(datos.join("novedades.json")).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()))
    }

    pub fn de(&self, datos: &Path, id: &str) -> Option<DeUnPrograma> {
        self.con(datos, |t| t.get(id).cloned())
    }

    pub fn mirando(&self) -> Vec<String> {
        self.mirando.lock().unwrap().clone()
    }

    /// Mira un programa (entero o una parte) y lo guarda. Si algo falla, se apunta en su sitio y lo demás sigue.
    pub fn mirar(&self, app: &AppHandle, p: &Programa, que: Que) {
        loop {
            let mut m = self.mirando.lock().unwrap();
            if !m.contains(&p.id) {
                m.push(p.id.clone());
                break;
            }
            drop(m);
            // Entero ya se está mirando. Una parte se pide porque acaba de cambiar: se espera y se mira.
            if que == Que::Todo {
                return;
            }
            std::thread::sleep(Duration::from_millis(300));
        }
        let st = app.state::<crate::App>();
        let (r, datos) = (&st.raiz, st.datos.dir());
        let mut d = self.de(datos, &p.id).unwrap_or_default();
        if matches!(que, Que::Todo | Que::Programa) {
            let instalada = st.detalles.version(p, r, true).map(|v| v.version).unwrap_or_default();
            d.programa = programa(p, r, &instalada, d.programa.as_ref());
        }
        if matches!(que, Que::Todo | Que::Nodos(_)) {
            let toca = |c: &Path| match &que {
                Que::Nodos(l) => l.iter().any(|n| c.file_name().is_some_and(|x| x.to_string_lossy() == *n)),
                _ => true,
            };
            let de_antes = |c: &Path| d.nodos.iter().find(|x| c.file_name().is_some_and(|n| n.to_string_lossy() == x.nombre)).cloned();
            d.nodos = carpetas_nodos(p, r).iter().filter_map(|c| if toca(c) { de_nodo(c, &d.nodos) } else { de_antes(c) }).collect();
        }
        // Un nodo puede traer otros paquetes.
        match paquetes(p, r) {
            Ok((v, faltan)) => (d.paquetes, d.faltan, d.paquetes_error) = (v, faltan, None),
            Err(e) => d.paquetes_error = Some(format!("{e:#}")),
        }
        if que == Que::Todo {
            d.cuando = ahora();
        }
        self.con(datos, |t| {
            t.insert(p.id.clone(), d);
            let tmp = datos.join("novedades.json.tmp");
            let guardar = || -> Result<()> {
                std::fs::create_dir_all(datos)?;
                std::fs::write(&tmp, serde_json::to_vec(t)?)?;
                Ok(std::fs::rename(&tmp, datos.join("novedades.json"))?)
            };
            if let Err(e) = guardar() {
                eprintln!("no se pudieron guardar las novedades: {e:#}");
            }
        });
        self.mirando.lock().unwrap().retain(|x| *x != p.id);
    }
}

/// Mira todos los programas, en segundo plano.
pub fn mirar_todos(app: &AppHandle) {
    let app = app.clone();
    std::thread::spawn(move || {
        let st = app.state::<crate::App>();
        for p in st.manifiestos() {
            st.novedades.mirar(&app, &p, Que::Todo);
        }
    });
}

/// Dos veces al día, contando desde la última vez aunque K-Lab se haya cerrado por medio.
pub fn vigilar(app: AppHandle) {
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(60));
        loop {
            let st = app.state::<crate::App>();
            for p in st.manifiestos() {
                // Si falló la conexión, se repite antes.
                let cada = |d: &DeUnPrograma| if d.fallos().iter().any(|f| pasajero(&f.motivo)) { REPETIR_S } else { CADA_S };
                if st.novedades.de(st.datos.dir(), &p.id).is_none_or(|d| ahora() - d.cuando > cada(&d)) {
                    st.novedades.mirar(&app, &p, Que::Todo);
                }
            }
            std::thread::sleep(Duration::from_secs(600));
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compara_versiones() {
        assert!(mayor("v285", "v284"));
        assert!(!mayor("0.14.2", "0.14.2"));
        assert!(mayor("0.14.10", "0.14.9"));
        assert!(mayor("1.1", "1.0.9"));
        assert!(!mayor("1.0", "1.0.0"));
        assert!(mayor("prism-b12400-abc", "12368"));
        assert!(!mayor("b13435", "13435"));
    }

    #[test]
    fn fechas_y_calma() {
        assert_eq!(dia("1970-01-02T03:00:00Z"), Some(86400.0));
        assert_eq!(dia("2024-03-01"), Some(1709251200.0));
        assert_eq!(dia("ayer"), None);
        let c = |f: &str| vec![Cambio { fecha: "2999-01-01".into(), ..Default::default() }, Cambio { fecha: f.into(), ..Default::default() }];
        assert!(toca_avisar(&c("2020-01-01"), 7));
        assert!(!toca_avisar(&c("2999-01-01"), 7));
        assert!(toca_avisar(&c("2999-01-01"), 0));
    }

    #[test]
    fn explica_las_marcas_del_registro() {
        let v = json!([
            { "version": "2", "status": "NodeVersionStatusFlagged", "status_reason": r#"{"message": "policy-v0.10: code-execution, ssrf", "statusHistory": [{"message": "policy-v0.5: path-traversal"}]}"# },
            { "version": "1", "status": "NodeVersionStatusActive" },
        ]);
        assert_eq!(por_que_marcada(&v, "2", "1"), "El análisis automático del registro de ComfyUI cree que puede ejecutar código, conectarse a la dirección que le digan. La que tienes no lo está");
        assert_eq!(por_que_marcada(&Value::Null, "2", "1"), "El análisis automático del registro de ComfyUI ha visto algo que revisar");
    }

    #[test]
    fn si_falla_vale_lo_ultimo_que_se_vio() {
        let vista = Novedad { instalada: "1".into(), ultima: "2".into(), hay: true, ..Default::default() };
        let n = con_error(Some(&vista), "1", &anyhow::anyhow!("sin red"));
        assert!(n.hay && n.ultima == "2" && n.error.as_deref() == Some("sin red"));
        assert!(!con_error(None, "1", &anyhow::anyhow!("sin red")).hay);
        // Lo que se sabía era de otra versión: no vale, pero el fallo sigue siendo desde la primera vez.
        let antigua = Novedad { error: Some("x".into()), error_desde: Some(5.0), ..vista };
        let n = con_error(Some(&antigua), "3", &anyhow::anyhow!("sin red"));
        assert!(!n.hay && n.error_desde == Some(5.0));
    }

    #[test]
    fn solo_avisa_de_los_fallos_que_importan() {
        let f = |error: &str, hace: f64| Novedad { error: Some(error.into()), error_desde: Some(ahora() - hace), ..Default::default() }.fallo().unwrap().avisar;
        assert!(f("no existe https://x.es/y", 0.0));
        assert!(!f("no se pudo preguntar a pypi.org: io", 60.0));
        assert!(f("no se pudo preguntar a pypi.org: io", FALLO_LARGO_S + 60.0));
        assert!(Novedad::default().fallo().is_none());
    }

    #[test]
    fn saca_el_repo() {
        for u in ["https://github.com/a/b.git", "git@github.com:a/b.git", "https://github.com/a/b/"] {
            assert_eq!(repo_de(u).as_deref(), Some("a/b"), "{u}");
        }
        assert_eq!(repo_de("http://localhost:3000/a/b.git"), None);
    }
}
