//! La pasarela de los modelos de lenguaje. K-Lab escucha donde escuchaba Llama-Swap (8082) y le pasa lo que llega, igual
//! que entró: los programas no notan la diferencia. Lo que añade:
//! - si Llama-Swap está cerrado, lo arranca cuando hace falta;
//! - pide el turno de la gráfica (GPU Swap) por los programas que no lo piden, como Open WebUI;
//! - apunta quién pide qué modelo y lo que tarda, para enseñarlo en la ficha.
//!
//! Qué puerto, qué motor y qué recurso usa cada modelo lo dice el manifiesto (`[pasarela]`). Si el puerto está ocupado
//! (Llama-Swap abierto a mano sin K-Lab lo coge él), se espera a que quede libre.

use std::collections::{HashMap, VecDeque};
use std::net::{IpAddr, SocketAddr};
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::task::{Context as Ctx, Poll};
use std::time::{Duration, Instant};

use axum::{
    Router,
    body::Body,
    extract::{ConnectInfo, Request, State},
    http::{HeaderValue, Method, StatusCode, header},
    response::{IntoResponse, Response},
};
use klab_core::{Programa, estado::puertos_en_escucha, manifiesto::Pasarela, red};
use serde::Serialize;
use serde_json::{Value, json};
use tauri::{AppHandle, Manager};

use crate::{App, gpu, novedades::ahora};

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
    arranque: tokio::sync::Mutex<()>,
}

impl Llm {
    fn cambiar(&self, id: u64, f: impl FnOnce(&mut Peticion)) {
        if let Some(p) = self.peticiones.lock().unwrap().iter_mut().find(|p| p.id == id) {
            f(p);
        }
    }
}

/// El programa que hace de motor de la pasarela (Llama-Swap).
fn motor(app: &App) -> Option<(Programa, Pasarela)> {
    app.manifiestos().into_iter().find_map(|p| p.pasarela.clone().map(|g| (p, g)))
}

// ---------- Escuchar ----------

/// Escucha siempre que el puerto esté libre, en IPv4 e IPv6 (`localhost` prueba antes `::1`).
pub fn vigilar(app: AppHandle) {
    let Some((_, g)) = motor(&app.state::<App>()) else { return };
    tauri::async_runtime::spawn(async move {
        let router = Router::new().fallback(recibir).with_state(app.clone()).into_make_service_with_connect_info::<SocketAddr>();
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
    // GPU Swap pregunta por lo cargado cada pocos segundos: eso no arranca nada.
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
        return match asegurar(&app, &p, g.motor).await {
            Ok(()) => crate::pasarela::pasar(req, "", g.motor).await,
            Err(e) => fallo(StatusCode::SERVICE_UNAVAILABLE, &e),
        };
    }

    let (mut partes, cuerpo) = req.into_parts();
    let Ok(cuerpo) = axum::body::to_bytes(cuerpo, MAX_CUERPO).await else { return fallo(StatusCode::PAYLOAD_TOO_LARGE, "la petición es demasiado grande") };
    // El cuerpo ya está entero: sin trozos ni «100-continue», y con su tamaño.
    partes.headers.remove(header::TRANSFER_ENCODING);
    partes.headers.remove(header::EXPECT);
    partes.headers.insert(header::CONTENT_LENGTH, HeaderValue::from(cuerpo.len()));
    let modelo = serde_json::from_slice::<Value>(&cuerpo).ok().and_then(|v| v["model"].as_str().map(str::to_string)).unwrap_or_default();
    let req = Request::from_parts(partes, Body::from(cuerpo));

    let (programa, quien) = {
        let app = app.clone();
        aparte(move || quien(&app, de, g.puerto)).await.unwrap_or((None, de.ip().to_string()))
    };
    let llm = &app.state::<App>().llm;
    let id = llm.siguiente.fetch_add(1, Ordering::Relaxed);
    {
        let mut l = llm.peticiones.lock().unwrap();
        l.push_front(Peticion { id, cuando: ahora(), programa, quien: quien.clone(), modelo: modelo.clone(), estado: "turno", codigo: None, turno_s: None, primera_s: None, total_s: None, tokens: None });
        l.truncate(RECORDADAS);
    }
    // Desde aquí, si quien pide se va, se suelta todo y la petición queda como cortada.
    let mut marca = Marca { app: app.clone(), id, inicio: Instant::now(), turno: None, acabada: false };

    if let Err(e) = asegurar(&app, &p, g.motor).await {
        marca.acabar(Some(503), None);
        return fallo(StatusCode::SERVICE_UNAVAILABLE, &e);
    }
    if let Some(recurso) = g.recurso(&modelo).map(str::to_string) {
        marca.turno = aparte(move || Turno::pedir(&recurso, &quien)).await.flatten();
    }
    let s = marca.segundos();
    llm.cambiar(id, |p| (p.estado, p.turno_s) = ("motor", Some(s)));

    let resp = crate::pasarela::pasar(req, "", g.motor).await;
    let codigo = resp.status().as_u16();
    llm.cambiar(id, |p| p.codigo = Some(codigo));
    resp.map(|b| Body::new(Seguida { cuerpo: b, marca, empezada: false, cola: Vec::new() }))
}

/// Llama-Swap escucha, o se arranca (una sola vez aunque pregunten varios).
async fn asegurar(app: &AppHandle, p: &Programa, puerto: u16) -> Result<(), String> {
    if puertos_en_escucha().contains(&puerto) {
        return Ok(());
    }
    let st = app.state::<App>();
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
            return Ok(());
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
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
    if let Some((id, nombre, _)) = st.llm.quienes.lock().unwrap().get(&pid).filter(|x| x.2.elapsed() < Duration::from_secs(600)) {
        return (id.clone(), nombre.clone());
    }
    let (id, nombre) = st.de_quien(pid);
    st.llm.quienes.lock().unwrap().insert(pid, (id.clone(), nombre.clone(), Instant::now()));
    (id, nombre)
}

// ---------- El turno de la gráfica ----------

/// Un turno de GPU Swap pedido por la pasarela. Se renueva solo y se suelta al acabar.
struct Turno {
    id: String,
    acabado: Arc<AtomicBool>,
}

impl Turno {
    /// `None`: no hace falta o no se puede, y se sigue sin él. No se pide si alguien ya tiene ese recurso: Echo, Radio
    /// Slop y los demás piden el suyo antes de llamar, y ponerse a la cola detrás de otro que los espera a ellos los
    /// bloquearía a los dos. Con un juego o una pausa tampoco: se hace lo que se hacía antes de la pasarela.
    fn pedir(recurso: &str, cliente: &str) -> Option<Turno> {
        let e = gpu::leer("/estado")?;
        let lo_tiene = |t: &Value| t["necesita"].as_array().is_some_and(|l| l.iter().any(|r| r == recurso));
        if !e["bloqueo"].is_null() || e["activos"].as_array().is_some_and(|l| l.iter().any(lo_tiene)) {
            return None;
        }
        let desde = Instant::now();
        let mut t = gpu::enviar("/turno", &json!({ "cliente": cliente, "necesita": [recurso], "prioridad": "rapida", "segundos_estimados": 60, "aviso": false, "espera": 10 }))?;
        let id = t["id"].as_str()?.to_string();
        // Al soltarse (también si se deja de esperar), sale de la cola.
        let turno = Turno { id: id.clone(), acabado: Arc::default() };
        while matches!(t["estado"].as_str(), Some("esperando" | "avisando")) {
            if desde.elapsed() > ESPERA_TURNO {
                return None;
            }
            t = gpu::enviar(&format!("/turno/{id}/esperar"), &json!({ "espera": 10 }))?;
        }
        if t["estado"] != "activo" {
            return None;
        }
        let (acabado, cada) = (turno.acabado.clone(), t["renovar_cada"].as_f64().unwrap_or(10.0).clamp(1.0, 15.0));
        std::thread::spawn(move || {
            while !acabado.load(Ordering::Relaxed) {
                match gpu::enviar(&format!("/turno/{id}/renovar"), &json!({ "espera": cada })) {
                    // Otro lo necesita o ya no es nuestro: se suelta. Si hace falta sitio, GPU Swap descarga el modelo.
                    Some(v) if v["cancelar"] == true || v["estado"] != "activo" => return gpu::quitar(&format!("/turno/{id}")),
                    Some(_) => {}
                    None => std::thread::sleep(Duration::from_secs(2)),
                }
            }
        });
        Some(turno)
    }
}

impl Drop for Turno {
    fn drop(&mut self) {
        if !self.acabado.swap(true, Ordering::Relaxed) {
            let id = std::mem::take(&mut self.id);
            std::thread::spawn(move || gpu::quitar(&format!("/turno/{id}")));
        }
    }
}

// ---------- Seguir la respuesta ----------

/// Lo que dura una petición: al soltarse devuelve el turno y, si no había acabado, la apunta como cortada.
struct Marca {
    app: AppHandle,
    id: u64,
    inicio: Instant,
    turno: Option<Turno>,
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
}

fn sin_variante(modelo: &str) -> &str {
    modelo.split(':').next().unwrap_or(modelo)
}

/// Lo cargado y las últimas peticiones.
pub fn estado(app: &App) -> Option<Value> {
    let (_, g) = motor(app)?;
    let encendido = puertos_en_escucha().contains(&g.motor);
    let peticiones: Vec<Peticion> = app.llm.peticiones.lock().unwrap().iter().cloned().collect();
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
            Cargado { estado: m["state"].as_str().unwrap_or_default().into(), quien: ultima.map(|p| p.quien.clone()), cuando: ultima.map(|p| p.cuando), modelo }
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
    gpu::enviar_a(&format!("http://127.0.0.1:{}/api/models/unload/{modelo}", g.motor)).map_err(|e| format!("no se ha podido descargar: {e:#}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lee_los_tokens_del_final() {
        assert_eq!(tokens(br#"data: {"usage":{"completion_tokens":3}} data: {"usage":{"prompt_tokens":9,"completion_tokens": 120}} data: [DONE]"#), Some(120));
        assert_eq!(tokens(b"data: [DONE]"), None);
        assert_eq!(sin_variante("qwen4:nothink"), "qwen4");
    }
}
