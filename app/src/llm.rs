//! La pasarela de los modelos de lenguaje. K-Lab escucha donde escuchaba Llama-Swap (8082) y le pasa lo que llega, igual
//! que entró: los programas no notan la diferencia. Lo que añade:
//! - si Llama-Swap está cerrado, lo arranca cuando hace falta;
//! - pide el turno de la gráfica (reparto.rs) por los programas que no lo piden, como Open WebUI;
//! - apunta quién pide qué modelo y lo que tarda, para enseñarlo en la ficha.
//!
//! Lo de `/v1/audio/` va a los motores de voz (`[voz]` en su manifiesto), con el mismo trato: los programas tienen una sola
//! dirección para todo. Cada motor es un programa; cuál atiende lo dice `model` (su id) o, si no, es el normal de los que
//! hablan o de los que oyen. El que usa la gráfica pide turno; el que va en la CPU, no.
//!
//! Qué puerto, qué motor y qué recurso usa cada modelo lo dice el manifiesto (`[pasarela]`). Si el puerto está ocupado
//! (Llama-Swap abierto a mano sin K-Lab lo coge él), se espera a que quede libre.

use std::collections::{HashMap, VecDeque};
use std::net::{IpAddr, SocketAddr};
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::task::{Context as Ctx, Poll};
use std::time::{Duration, Instant};

use axum::{
    Router,
    body::Body,
    extract::{ConnectInfo, Request, State},
    http::{HeaderValue, Method, StatusCode, header},
    response::{IntoResponse, Response},
};
use klab_core::{Programa, estado::puertos_en_escucha, manifiesto::{HaceVoz, Pasarela, Voz}, red};
use parking_lot::Mutex;
use serde::Serialize;
use serde_json::{Value, json};
use tauri::{AppHandle, Manager};

use crate::{
    App, gpu,
    novedades::ahora,
    reparto::{self, TurnoPropio},
};

/// Las peticiones que se recuerdan.
const RECORDADAS: usize = 60;
/// Una petición con imágenes puede ser grande.
const MAX_CUERPO: usize = 256 * 1024 * 1024;
/// Lo que se espera el turno. Pasado esto se sigue sin él, como antes de la pasarela.
const ESPERA_TURNO: Duration = Duration::from_secs(120);
const ESPERA_MOTOR: Duration = Duration::from_secs(30);

#[derive(Clone, Serialize)]
pub struct Peticion {
    id: u64,
    cuando: f64,
    /// El programa de K-Lab que la hace, si es uno.
    programa: Option<String>,
    /// Quién la hace: el programa, el ejecutable o la dirección desde la que llega.
    quien: String,
    modelo: String,
    /// El motor de voz que la atiende, si es de voz.
    voz: Option<String>,
    /// `turno` (espera la gráfica), `motor` (el modelo carga o piensa), `responde`, `bien`, `mal` o `cortada`.
    estado: &'static str,
    codigo: Option<u16>,
    /// Segundos desde que llegó: hasta tener el turno, hasta la primera respuesta y hasta el final.
    turno_s: Option<f64>,
    primera_s: Option<f64>,
    total_s: Option<f64>,
    tokens: Option<u32>,
}

#[derive(Default)]
pub struct Llm {
    siguiente: AtomicU64,
    peticiones: Mutex<VecDeque<Peticion>>,
    /// Si K-Lab tiene el puerto.
    escucha: AtomicBool,
    /// De quién es cada proceso que ha preguntado: (programa, nombre, cuándo se miró).
    quienes: Mutex<HashMap<u32, (Option<String>, String, Instant)>>,
    /// Se abre o se cierra uno cada vez.
    pub arranque: tokio::sync::Mutex<()>,
    /// El `ttl` de cada modelo, en segundos, y de qué versión del archivo es.
    ttls: Mutex<(Option<std::time::SystemTime>, HashMap<String, u32>)>,
}

impl Llm {
    /// Si K-Lab tiene ya el puerto de los modelos.
    pub fn escuchando(&self) -> bool {
        self.escucha.load(Ordering::Relaxed)
    }

    /// Si hay una petición a medias de un motor de voz o, sin él, de los de lenguaje.
    pub fn atiende(&self, voz: Option<&str>) -> bool {
        self.peticiones.lock().iter().any(|p| p.voz.as_deref() == voz && matches!(p.estado, "turno" | "motor" | "responde"))
    }

    fn cambiar(&self, id: u64, f: impl FnOnce(&mut Peticion)) {
        if let Some(p) = self.peticiones.lock().iter_mut().find(|p| p.id == id) {
            f(p);
        }
    }
}

/// El programa que hace de motor de la pasarela (Llama-Swap).
pub fn motor(app: &App) -> Option<(Programa, Pasarela)> {
    app.manifiestos().into_iter().find_map(|p| p.pasarela.clone().map(|g| (p, g)))
}

/// El motor de voz al que le toca una petición de `/v1/audio/`.
fn motor_de_voz(lista: Vec<Programa>, ruta: &str, modelo: &str) -> Option<(Programa, Voz)> {
    let mut de_voz: Vec<(Programa, Voz)> = lista.into_iter().filter_map(|p| p.voz.clone().map(|v| (p, v))).collect();
    // Cargar vale para cualquiera, pero solo por su nombre.
    if ruta == "/v1/audio/load" {
        return de_voz.into_iter().find(|(p, _)| p.id == modelo);
    }
    let hace = if ruta == "/v1/audio/transcriptions" { HaceVoz::Oir } else { HaceVoz::Hablar };
    de_voz.retain(|(_, v)| v.hace == hace);
    // Los nombres de OpenAI (tts-1, whisper-1) no son de ninguno: el normal.
    let i = de_voz.iter().position(|(p, _)| p.id == modelo).or_else(|| de_voz.iter().position(|(_, v)| v.normal)).unwrap_or(0);
    (i < de_voz.len()).then(|| de_voz.swap_remove(i))
}

/// El `model` de una petición: en JSON o, si lleva un archivo, en su campo del formulario.
fn modelo_de(ruta: &str, cuerpo: &[u8]) -> String {
    static RE: std::sync::LazyLock<regex::bytes::Regex> = std::sync::LazyLock::new(|| regex::bytes::Regex::new(r#"(?-u)name="?model"?[^\r\n]*\r\n(?:[^\r\n]+\r\n)*\r\n([^\r\n]*)\r\n"#).unwrap());
    if ruta == "/v1/audio/transcriptions" {
        return RE.captures(cuerpo).map(|m| String::from_utf8_lossy(&m[1]).into_owned()).unwrap_or_default();
    }
    serde_json::from_slice::<Value>(cuerpo).ok().and_then(|v| v["model"].as_str().map(str::to_string)).unwrap_or_default()
}

// ---------- Escuchar ----------

/// Escucha siempre que el puerto esté libre, en IPv4 e IPv6 (`localhost` prueba antes `::1`).
pub fn vigilar(app: AppHandle) {
    let Some((_, g)) = motor(&app.state::<App>()) else { return };
    tauri::async_runtime::spawn(async move {
        let router = Router::new().fallback(recibir).layer(axum::middleware::from_fn_with_state(app.clone(), crate::puerta::por_origen)).with_state(app.clone()).into_make_service_with_connect_info::<SocketAddr>();
        loop {
            let cuatro = tokio::net::TcpListener::bind(("0.0.0.0", g.puerto)).await;
            let seis = tokio::net::TcpListener::bind(("::1", g.puerto)).await;
            if let (Ok(cuatro), Ok(seis)) = (cuatro, seis) {
                let st = app.state::<App>();
                st.llm.escucha.store(true, Ordering::Relaxed);
                tokio::select! {
                    _ = axum::serve(cuatro, router.clone()) => {}
                    _ = axum::serve(seis, router.clone()) => {}
                }
                st.llm.escucha.store(false, Ordering::Relaxed);
            }
            tokio::time::sleep(Duration::from_secs(2)).await;
        }
    });
}

fn fallo(codigo: StatusCode, texto: &str) -> Response {
    (codigo, axum::Json(json!({ "error": { "message": texto, "type": "k-lab", "code": codigo.as_u16() } }))).into_response()
}

async fn aparte<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> Option<T> {
    tokio::task::spawn_blocking(f).await.ok()
}

async fn recibir(State(app): State<AppHandle>, ConnectInfo(de): ConnectInfo<SocketAddr>, req: Request) -> Response {
    let Some((p, g)) = motor(&app.state::<App>()) else { return fallo(StatusCode::SERVICE_UNAVAILABLE, "K-Lab no tiene ningún motor de modelos") };
    let ruta = req.uri().path().to_string();
    let puerto = g.puerto;
    let audio = ruta.starts_with("/v1/audio/");
    let voz_para = |modelo: &str| {
        motor_de_voz(app.state::<App>().manifiestos(), &ruta, modelo).ok_or_else(|| match ruta.as_str() {
            "/v1/audio/load" => fallo(StatusCode::BAD_REQUEST, &format!("no hay ningún motor de voz «{modelo}»")),
            _ => fallo(StatusCode::SERVICE_UNAVAILABLE, "K-Lab no tiene ningún motor de voz para eso"),
        })
    };
    // Preguntar qué hay cargado no arranca nada.
    let arranca = ruta.starts_with("/v1/") || ruta.starts_with("/upstream/");
    if !arranca {
        if !puertos_en_escucha().contains(&g.motor) {
            return match ruta.as_str() {
                "/running" => axum::Json(json!({ "running": [] })).into_response(),
                "/health" | "/unload" => "OK".into_response(),
                r if r.starts_with("/api/models/unload") => "OK".into_response(),
                _ => (StatusCode::SERVICE_UNAVAILABLE, format!("{} está cerrado. Se abre solo cuando un programa pide un modelo.", p.nombre)).into_response(),
            };
        }
        return crate::pasarela::pasar(req, "", g.motor).await;
    }
    if req.method() != Method::POST {
        // Las voces que hay: `?model=` dice de cuál.
        let (p, motor) = if audio {
            let modelo = req.uri().query().unwrap_or_default().split('&').find_map(|x| x.strip_prefix("model=")).unwrap_or_default().to_string();
            match voz_para(&modelo) {
                Ok((p, v)) => (p, v.motor),
                Err(r) => return r,
            }
        } else {
            (p, g.motor)
        };
        let lista = ruta == "/v1/models" && req.method() == Method::GET;
        return match asegurar(&app, &p, motor).await {
            Ok(()) if lista => con_los_de_voz(req, motor, &app.state::<App>().manifiestos()).await,
            Ok(()) => crate::pasarela::pasar(req, "", motor).await,
            Err(e) => fallo(StatusCode::SERVICE_UNAVAILABLE, &e),
        };
    }

    let (mut partes, cuerpo) = req.into_parts();
    let Ok(cuerpo) = axum::body::to_bytes(cuerpo, MAX_CUERPO).await else { return fallo(StatusCode::PAYLOAD_TOO_LARGE, "la petición es demasiado grande") };
    // El cuerpo ya está entero: sin trozos ni «100-continue», y con su tamaño.
    partes.headers.remove(header::TRANSFER_ENCODING);
    partes.headers.remove(header::EXPECT);
    partes.headers.insert(header::CONTENT_LENGTH, HeaderValue::from(cuerpo.len()));
    let pedido = modelo_de(&ruta, &cuerpo);
    // Lo de voz, a su motor; lo demás, a Llama-Swap.
    let (p, motor, voz, recurso, modelo) = if audio {
        let (p, v) = match voz_para(&pedido) {
            Ok(x) => x,
            Err(r) => return r,
        };
        let que = match ruta.as_str() {
            "/v1/audio/load" => "Cargar",
            "/v1/audio/transcriptions" => "Oír",
            _ => "Hablar",
        };
        let id = p.id.clone();
        (p, v.motor, Some(id), v.recurso, que.to_string())
    } else {
        (p, g.motor, None, g.recurso(&pedido).map(str::to_string), pedido)
    };
    let req = Request::from_parts(partes, Body::from(cuerpo));

    let (programa, quien) = {
        let app = app.clone();
        aparte(move || quien(&app, de, puerto)).await.unwrap_or((None, de.ip().to_string()))
    };
    let llm = &app.state::<App>().llm;
    let id = llm.siguiente.fetch_add(1, Ordering::Relaxed);
    {
        let mut l = llm.peticiones.lock();
        l.push_front(Peticion { id, cuando: ahora(), programa, quien: quien.clone(), modelo, voz: voz.clone(), estado: "turno", codigo: None, turno_s: None, primera_s: None, total_s: None, tokens: None });
        // Echo pide mucha voz: que no se lleve por delante las de los modelos.
        let mut quedan = RECORDADAS;
        l.retain(|p| {
            let sobra = p.voz == voz && quedan == 0;
            quedan = quedan.saturating_sub(usize::from(p.voz == voz));
            !sobra
        });
    }
    // Desde aquí, si quien pide se va, se suelta todo y la petición queda como cortada.
    let mut marca = Marca { app: app.clone(), id, inicio: Instant::now(), turno: None, acabada: false };

    if let Err(e) = asegurar(&app, &p, motor).await {
        marca.acabar(Some(503), None);
        return fallo(StatusCode::SERVICE_UNAVAILABLE, &e);
    }
    if let Some(recurso) = recurso {
        marca.turno = reparto::turno_para(&app, &recurso, &quien, "rapida", ESPERA_TURNO).await;
    }
    let s = marca.segundos();
    llm.cambiar(id, |p| (p.estado, p.turno_s) = ("motor", Some(s)));

    let resp = crate::pasarela::pasar(req, "", motor).await;
    let codigo = resp.status().as_u16();
    llm.cambiar(id, |p| p.codigo = Some(codigo));
    resp.map(|b| Body::new(Seguida { cuerpo: b, marca, empezada: false, cola: Vec::new() }))
}

/// La lista de modelos de Llama-Swap, con los motores de voz detrás: se piden por la misma dirección.
async fn con_los_de_voz(mut req: Request, motor: u16, programas: &[Programa]) -> Response {
    // Comprimida no se podría leer.
    req.headers_mut().remove(header::ACCEPT_ENCODING);
    let (mut partes, cuerpo) = crate::pasarela::pasar(req, "", motor).await.into_parts();
    let Ok(cuerpo) = axum::body::to_bytes(cuerpo, MAX_CUERPO).await else { return fallo(StatusCode::BAD_GATEWAY, "Llama-Swap ha cortado la lista de modelos") };
    let cuerpo = match serde_json::from_slice::<Value>(&cuerpo) {
        Ok(mut v) if partes.status.is_success() && v["data"].is_array() => {
            v["data"].as_array_mut().expect("se acaba de mirar").extend(programas.iter().filter_map(|p| p.voz.as_ref().map(|x| modelo_de_voz(&p.id, x))));
            v.to_string().into()
        }
        _ => cuerpo,
    };
    partes.headers.remove(header::TRANSFER_ENCODING);
    partes.headers.insert(header::CONTENT_LENGTH, HeaderValue::from(cuerpo.len()));
    Response::from_parts(partes, Body::from(cuerpo))
}

/// Un motor de voz, escrito como los modelos de la lista de Llama-Swap. Lo que entra y lo que sale dice que no es de charla.
fn modelo_de_voz(id: &str, v: &Voz) -> Value {
    let (entra, sale) = if v.hace == HaceVoz::Oir { ("audio", "text") } else { ("text", "audio") };
    json!({ "id": id, "object": "model", "created": 0, "owned_by": "k-lab", "architecture": { "input_modalities": [entra], "modality": format!("{entra}->{sale}"), "output_modalities": [sale] } })
}

/// Llama-Swap escucha, o se arranca (una sola vez aunque pregunten varios).
pub async fn asegurar(app: &AppHandle, p: &Programa, puerto: u16) -> Result<(), String> {
    let st = app.state::<App>();
    st.reposo.tocar(&p.id);
    if !st.reposo.cerrando(&p.id) && puertos_en_escucha().contains(&puerto) {
        return Ok(());
    }
    let _uno = st.llm.arranque.lock().await;
    if puertos_en_escucha().contains(&puerto) {
        return Ok(());
    }
    if st.trabajos.de(&p.id).is_some_and(|t| t.fin.is_none()) {
        return Err(format!("{} se está actualizando: prueba dentro de un momento", p.nombre));
    }
    let (a, id) = (app.clone(), p.id.clone());
    aparte(move || crate::ordenes::ejecutar(&a, "accion", &json!({ "id": id, "que": "arrancar" }))).await.unwrap_or_else(|| Err("no se ha podido arrancar".into()))?;
    let fin = Instant::now() + ESPERA_MOTOR;
    while Instant::now() < fin {
        if puertos_en_escucha().contains(&puerto) {
            let (a, p) = (app.clone(), p.clone());
            let _ = aparte(move || crate::reposo::apuntar(&a.state::<App>(), &p)).await;
            return Ok(());
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    crate::notificar::no_arranca(&st, p, format!("Lleva {} s abierto y no responde.", ESPERA_MOTOR.as_secs()));
    Err(format!("{} no ha arrancado: mira su consola en K-Lab", p.nombre))
}

/// Quién hay al otro lado de una conexión: un programa de K-Lab, otro de este PC o una dirección de la red.
fn quien(app: &AppHandle, de: SocketAddr, puerto: u16) -> (Option<String>, String) {
    let fuera = || (None, de.ip().to_canonical().to_string());
    if !matches!(de.ip().to_canonical(), IpAddr::V4(i) if i.is_loopback()) && !de.ip().is_loopback() {
        return fuera();
    }
    let Some(pid) = red::pid_de_conexion(de.port(), puerto) else { return (None, "este PC".into()) };
    let st = app.state::<App>();
    if let Some((id, nombre, _)) = st.llm.quienes.lock().get(&pid).filter(|x| x.2.elapsed() < Duration::from_secs(600)) {
        return (id.clone(), nombre.clone());
    }
    let (id, nombre) = st.de_quien(pid);
    st.llm.quienes.lock().insert(pid, (id.clone(), nombre.clone(), Instant::now()));
    (id, nombre)
}

// ---------- Seguir la respuesta ----------

/// Lo que dura una petición: al soltarse devuelve el turno y, si no había acabado, la apunta como cortada.
struct Marca {
    app: AppHandle,
    id: u64,
    inicio: Instant,
    turno: Option<TurnoPropio>,
    acabada: bool,
}

impl Marca {
    fn segundos(&self) -> f64 {
        self.inicio.elapsed().as_secs_f64()
    }

    fn acabar(&mut self, codigo: Option<u16>, tokens: Option<u32>) {
        if std::mem::replace(&mut self.acabada, true) {
            return;
        }
        self.turno = None;
        let s = self.segundos();
        self.app.state::<App>().llm.cambiar(self.id, |p| {
            p.codigo = codigo.or(p.codigo);
            p.estado = if p.codigo.is_some_and(|c| c < 400) { "bien" } else { "mal" };
            (p.total_s, p.tokens) = (Some(s), tokens);
        });
    }
}

impl Drop for Marca {
    fn drop(&mut self) {
        if !self.acabada {
            let s = self.segundos();
            self.app.state::<App>().llm.cambiar(self.id, |p| (p.estado, p.total_s) = ("cortada", Some(s)));
        }
    }
}

/// La respuesta tal cual, apuntando cuándo empieza y cuándo acaba.
struct Seguida {
    cuerpo: Body,
    marca: Marca,
    empezada: bool,
    /// Lo último que ha pasado: ahí van los tokens.
    cola: Vec<u8>,
}

const COLA: usize = 8192;

/// Los tokens que ha escrito, de lo último de la respuesta.
fn tokens(cola: &[u8]) -> Option<u32> {
    static RE: std::sync::LazyLock<regex::bytes::Regex> = std::sync::LazyLock::new(|| regex::bytes::Regex::new(r#""completion_tokens"\s*:\s*(\d+)"#).unwrap());
    let m = RE.captures_iter(cola).last()?;
    std::str::from_utf8(&m[1]).ok()?.parse().ok()
}

impl hyper::body::Body for Seguida {
    type Data = axum::body::Bytes;
    type Error = axum::Error;

    fn poll_frame(mut self: Pin<&mut Self>, cx: &mut Ctx<'_>) -> Poll<Option<Result<hyper::body::Frame<Self::Data>, Self::Error>>> {
        let r = Pin::new(&mut self.cuerpo).poll_frame(cx);
        match &r {
            Poll::Ready(Some(Ok(f))) => {
                if let Some(d) = f.data_ref().filter(|d| !d.is_empty()) {
                    if !std::mem::replace(&mut self.empezada, true) {
                        let s = self.marca.segundos();
                        self.marca.app.state::<App>().llm.cambiar(self.marca.id, |p| (p.estado, p.primera_s) = ("responde", Some(s)));
                    }
                    let d = &d[d.len().saturating_sub(COLA)..];
                    self.cola.extend_from_slice(d);
                    let sobra = self.cola.len().saturating_sub(COLA);
                    self.cola.drain(..sobra);
                }
                // Con el tamaño dicho de antemano, nadie vuelve a preguntar tras el último trozo.
                if self.cuerpo.is_end_stream() {
                    let t = tokens(&self.cola);
                    self.marca.acabar(None, t);
                }
            }
            Poll::Ready(None) => {
                let t = tokens(&self.cola);
                self.marca.acabar(None, t);
            }
            _ => {}
        }
        r
    }

    fn is_end_stream(&self) -> bool {
        self.cuerpo.is_end_stream()
    }

    fn size_hint(&self) -> hyper::body::SizeHint {
        self.cuerpo.size_hint()
    }
}

// ---------- Para la interfaz ----------

#[derive(Serialize)]
struct Cargado {
    modelo: String,
    estado: String,
    /// Quién lo ha usado el último, y cuándo.
    quien: Option<String>,
    cuando: Option<f64>,
    /// No se descarga por no usarse (`--fijo`).
    fijo: bool,
}

fn sin_variante(modelo: &str) -> &str {
    modelo.split(':').next().unwrap_or(modelo)
}

/// Lo mismo, de un motor de voz.
pub fn estado_voz(app: &App, id: &str) -> Option<Value> {
    let (_, g) = motor(app)?;
    let p = app.manifiestos().into_iter().find(|p| p.id == id)?;
    let puerto = p.voz?.motor;
    let encendido = puertos_en_escucha().contains(&puerto);
    let peticiones: Vec<Peticion> = app.llm.peticiones.lock().iter().filter(|p| p.voz.as_deref() == Some(id)).cloned().collect();
    let dicho = encendido.then(|| gpu::leer_de(&format!("http://127.0.0.1:{puerto}/estado"))).flatten().unwrap_or_default();
    // El modelo, por el nombre de su carpeta.
    let modelo = p.modelos.first().and_then(|m| m.rsplit('\\').next()).unwrap_or(&p.nombre).to_string();
    let ultima = peticiones.first();
    let cargados: Vec<Cargado> = (dicho["cargado"] == true).then(|| Cargado { modelo, estado: "ready".into(), quien: ultima.map(|p| p.quien.clone()), cuando: ultima.map(|p| p.cuando), fijo: false }).into_iter().collect();
    Some(json!({ "puerto": g.puerto, "motor": puerto, "escucha": app.llm.escucha.load(Ordering::Relaxed), "encendido": encendido, "cargados": cargados, "peticiones": peticiones }))
}

/// Lo cargado y las últimas peticiones.
pub fn estado(app: &App) -> Option<Value> {
    let (_, g) = motor(app)?;
    let encendido = puertos_en_escucha().contains(&g.motor);
    let peticiones: Vec<Peticion> = app.llm.peticiones.lock().iter().filter(|p| p.voz.is_none()).cloned().collect();
    let dicho = encendido.then(|| gpu::leer_de(&format!("http://127.0.0.1:{}/running", g.motor))).flatten();
    let cargados: Vec<Cargado> = dicho
        .as_ref()
        .and_then(|v| v["running"].as_array())
        .into_iter()
        .flatten()
        .filter(|m| m["state"] != "stopped")
        .map(|m| {
            let modelo = m["model"].as_str().unwrap_or_default().to_string();
            let ultima = peticiones.iter().find(|p| sin_variante(&p.modelo) == modelo);
            Cargado { estado: m["state"].as_str().unwrap_or_default().into(), quien: ultima.map(|p| p.quien.clone()), cuando: ultima.map(|p| p.cuando), fijo: app.reposo.fijo(&modelo), modelo }
        })
        .collect();
    Some(json!({ "puerto": g.puerto, "motor": g.motor, "escucha": app.llm.escucha.load(Ordering::Relaxed), "encendido": encendido, "cargados": cargados, "peticiones": peticiones }))
}

/// Saca un modelo de la gráfica.
pub fn descargar(app: &App, modelo: &str) -> Result<(), String> {
    let (_, g) = motor(app).ok_or("no hay ningún motor de modelos")?;
    // Solo uno de los cargados: el nombre va en la dirección.
    let v = estado(app).unwrap_or_default();
    if !v["cargados"].as_array().is_some_and(|l| l.iter().any(|m| m["modelo"] == modelo)) {
        return Err("ese modelo no está cargado".into());
    }
    gpu::enviar_a(&format!("http://127.0.0.1:{}/api/models/unload/{modelo}", g.motor), None).map_err(|e| format!("no se ha podido descargar: {e:#}"))
}

// ---------- Los modelos que sirve ----------

/// Los modelos del archivo de Llama-Swap, con sus alias.
pub fn nombres(app: &App) -> Vec<(String, Vec<String>)> {
    let Ok((_, ruta, _)) = archivo_modelos(app) else { return Vec::new() };
    let l = std::fs::read_to_string(ruta).ok().and_then(|s| klab_core::llamaswap::leer(&s.replace("\r\n", "\n")).ok()).unwrap_or_default();
    l.into_iter().map(|m| (m.id, m.alias)).collect()
}

/// Los modelos que tiene cargados Llama-Swap.
pub fn cargados(motor: u16) -> Vec<String> {
    if !puertos_en_escucha().contains(&motor) {
        return Vec::new();
    }
    let v = gpu::leer_de(&format!("http://127.0.0.1:{motor}/running")).unwrap_or_default();
    v["running"].as_array().into_iter().flatten().filter(|m| m["state"] != "stopped").filter_map(|m| m["model"].as_str().map(str::to_string)).collect()
}

/// El archivo de modelos de Llama-Swap: de quién es, dónde está y dónde van sus copias.
fn archivo_modelos(app: &App) -> anyhow::Result<(Programa, std::path::PathBuf, std::path::PathBuf)> {
    use anyhow::Context;
    let (p, _) = motor(app).context("no hay ningún motor de modelos")?;
    let c = p.configuracion.iter().find(|c| c.ruta.ends_with(".yaml")).context("el motor no tiene su archivo de modelos")?;
    let (ruta, copias) = (p.carpeta_extra(&app.raiz, c), crate::detalle::copias(app.datos.dir(), &p.id, &c.ruta));
    Ok((p, ruta, copias))
}

/// Los segundos sin uso tras los que se descarga un modelo, si los dice su archivo. Con 0, nunca.
pub fn ttl(app: &App, modelo: &str) -> Option<u32> {
    let (_, ruta, _) = archivo_modelos(app).ok()?;
    let version = std::fs::metadata(&ruta).and_then(|m| m.modified()).ok();
    let mut t = app.llm.ttls.lock();
    if t.0 != version || version.is_none() {
        let l = std::fs::read_to_string(&ruta).ok().and_then(|s| klab_core::llamaswap::leer(&s.replace("\r\n", "\n")).ok()).unwrap_or_default();
        *t = (version, l.into_iter().filter_map(|m| Some((m.id, m.ttl?))).collect());
    }
    t.1.get(modelo).copied()
}

/// El tiempo sin uso general ha cambiado: los modelos que lo seguían lo siguen siguiendo.
pub fn cambiar_general(app: &App, antes: u32, ahora: u32) -> anyhow::Result<()> {
    let Ok((p, ruta, copias)) = archivo_modelos(app) else { return Ok(()) };
    let archivo = klab_core::configuracion::leer(&ruta, &copias)?;
    let texto = klab_core::llamaswap::cambiar_ttl(&archivo.texto, antes, ahora)?;
    if texto != archivo.texto {
        validar(&p.carpeta(&app.raiz), &texto, app.datos.dir())?;
        klab_core::configuracion::guardar(&ruta, &copias, &texto, &archivo.marca, &crate::detalle::fecha())?;
        app.detalles.olvidar();
    }
    Ok(())
}

/// Los modelos del archivo de Llama-Swap y los GGUF que se le pueden añadir. `cambiar` (`id`, `contexto`, `ttl`), `poner` (`id`,
/// `ruta`, `ver`, `contexto`, `ttl`) y `quitar` (el nombre) lo cambian antes: con copia, y solo si Llama-Swap lo da por bueno.
pub fn modelos(app: &App, a: &Value) -> anyhow::Result<Value> {
    use anyhow::Context;
    use klab_core::{configuracion, llamaswap, modelos::mmproj_de};
    let (p, ruta, copias) = archivo_modelos(app)?;
    let archivo = configuracion::leer(&ruta, &copias)?;
    let mut texto = archivo.texto.clone();
    let del_disco = app.detalles.modelos(&app.manifiestos(), &app.raiz, false);
    let dicho = |k: &str| a.get(k).filter(|v| !v.is_null());
    let nombre = |v: &Value| v["id"].as_str().map(str::to_string).context("falta el modelo");
    if let Some(v) = dicho("cambiar") {
        texto = llamaswap::cambiar(&texto, &nombre(v)?, &llamaswap::Cambios { contexto: numero(v, "contexto")?, ttl: numero(v, "ttl")? })?;
    }
    if let Some(v) = dicho("poner") {
        // Solo uno de la lista: la ruta viene de la web.
        let m = del_disco.iter().find(|m| v["ruta"] == m.ruta.as_str()).context("no existe ese archivo")?;
        let mmproj = if v["ver"] == true { Some(mmproj_de(std::path::Path::new(&m.ruta)).context("le falta su mmproj, con lo que ve las imágenes")?.display().to_string()) } else { None };
        texto = llamaswap::poner(&texto, &llamaswap::Nuevo { id: nombre(v)?, archivo: m.ruta.clone(), mmproj, contexto: numero(v, "contexto")?.context("falta el contexto")?, ttl: numero(v, "ttl")?.context("falta el tiempo sin uso")? })?;
    }
    if let Some(v) = dicho("quitar") {
        texto = llamaswap::quitar(&texto, v.as_str().context("falta el modelo")?)?;
    }
    if texto != archivo.texto {
        validar(&p.carpeta(&app.raiz), &texto, app.datos.dir())?;
        configuracion::guardar(&ruta, &copias, &texto, &archivo.marca, &crate::detalle::fecha())?;
        app.detalles.olvidar();
    }
    let l = llamaswap::leer(&texto)?;
    // Los que no están ya en el archivo. Fuera los que solo sirven para ver imágenes, los de embeddings (piden otra orden) y los
    // de Strata, que los carga él con su perfil.
    let sueltos: Vec<Value> = del_disco
        .iter()
        .filter(|m| m.grupo == "Texto" && m.ruta.to_lowercase().ends_with(".gguf") && !m.ruta.to_lowercase().contains("mmproj") && !m.usan.iter().any(|u| u == "strata"))
        .filter(|m| !l.iter().any(|x| x.archivo.as_deref().is_some_and(|f| m.ruta.ends_with(&format!("\\{f}")))))
        .filter(|m| crate::sandbox::escribe_texto(std::path::Path::new(&m.ruta)))
        .map(|m| json!({ "nombre": m.nombre, "variante": m.variante, "ruta": m.ruta, "ve": mmproj_de(std::path::Path::new(&m.ruta)).is_some() }))
        .collect();
    Ok(json!({ "modelos": l, "sueltos": sueltos }))
}

fn numero(v: &Value, k: &str) -> anyhow::Result<Option<u32>> {
    match v.get(k) {
        None | Some(Value::Null) => Ok(None),
        Some(n) => n.as_u64().and_then(|n| u32::try_from(n).ok()).map(Some).ok_or_else(|| anyhow::anyhow!("{k}: tiene que ser un número entero")),
    }
}

/// Que Llama-Swap entiende esa configuración, sin abrirlo ni tocar la suya.
fn validar(carpeta: &std::path::Path, texto: &str, datos: &std::path::Path) -> anyhow::Result<()> {
    use std::os::windows::process::CommandExt;
    let f = datos.join("llama-swap-comprobar.yaml");
    std::fs::write(&f, texto)?;
    let r = std::process::Command::new(carpeta.join("llama-swap.exe")).arg("-config").arg(&f).arg("-validate").current_dir(carpeta).creation_flags(0x0800_0000).output();
    let _ = std::fs::remove_file(&f);
    let r = r?;
    let dice = format!("{}{}", String::from_utf8_lossy(&r.stdout), String::from_utf8_lossy(&r.stderr));
    anyhow::ensure!(r.status.success(), "Llama-Swap no da por buena esa configuración, y no se ha guardado: {}", dice.trim());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn el_modelo_de_una_peticion() {
        let form = b"--x\r\nContent-Disposition: form-data; name=\"file\"; filename=\"a\"\r\n\r\n\xff\x00\r\n--x\r\nContent-Disposition: form-data; name=\"model\"\r\n\r\nparakeet\r\n--x--\r\n";
        assert_eq!(modelo_de("/v1/audio/transcriptions", form), "parakeet");
        assert_eq!(modelo_de("/v1/audio/transcriptions", b"--x--\r\n"), "");
        assert_eq!(modelo_de("/v1/audio/speech", br#"{"model":"tts-1"}"#), "tts-1");
    }

    #[test]
    fn cada_peticion_de_voz_a_su_motor() {
        let p = |id: &str, hace: &str, normal: bool| {
            let mut p: Programa = toml::from_str(&format!("nombre = \"{id}\"\ncategoria = \"Voz\"\ncarpeta = \"x\"\n[voz]\nhace = \"{hace}\"\nmotor = 1\nnormal = {normal}")).unwrap();
            p.id = id.into();
            p
        };
        let lista = || vec![p("a-otra", "hablar", false), p("libra", "hablar", true), p("parakeet", "oir", true)];
        let toca = |ruta: &str, modelo: &str| motor_de_voz(lista(), ruta, modelo).map(|x| x.0.id);
        assert_eq!(toca("/v1/audio/speech", "tts-1").as_deref(), Some("libra"));
        assert_eq!(toca("/v1/audio/speech", "a-otra").as_deref(), Some("a-otra"));
        assert_eq!(toca("/v1/audio/speech", "parakeet").as_deref(), Some("libra"));
        assert_eq!(toca("/v1/audio/transcriptions", "whisper-1").as_deref(), Some("parakeet"));
        assert_eq!(toca("/v1/audio/load", "parakeet").as_deref(), Some("parakeet"));
        assert_eq!(toca("/v1/audio/load", "nada"), None);
    }

    #[test]
    fn los_de_voz_en_la_lista() {
        let v = |hace: &str| toml::from_str::<Voz>(&format!("hace = \"{hace}\"\nmotor = 1")).unwrap();
        let (habla, oye) = (modelo_de_voz("libra", &v("hablar")), modelo_de_voz("parakeet", &v("oir")));
        assert_eq!((habla["id"].as_str(), habla["architecture"]["modality"].as_str()), (Some("libra"), Some("text->audio")));
        assert_eq!(oye["architecture"]["output_modalities"], json!(["text"]));
    }

    #[test]
    fn lee_los_tokens_del_final() {
        assert_eq!(tokens(br#"data: {"usage":{"completion_tokens":3}} data: {"usage":{"prompt_tokens":9,"completion_tokens": 120}} data: [DONE]"#), Some(120));
        assert_eq!(tokens(b"data: [DONE]"), None);
        assert_eq!(sin_variante("qwen4:nothink"), "qwen4");
    }
}
