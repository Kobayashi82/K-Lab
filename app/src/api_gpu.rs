//! La API del 8095, la misma que tenía GPU Swap: Echo, Radio Slop, Anyone y K-Fitness la usan con su copia de
//! `gpuswap_cliente.py` y no notan el cambio.
//!
//! ```text
//! POST   /turno                {cliente, necesita, prioridad, segundos_estimados, aviso, espera, pid}
//!                              → 200 {id, estado: "activo" | "esperando"...} | 409 {denegado} | 400
//! POST   /turno/{id}/esperar   {espera}
//! POST   /turno/{id}/renovar   {espera} → renueva y escucha hasta que cambie → 200 | 410 si ya acabó | 404
//! GET    /turno/{id}           DELETE /turno/{id} → 204
//! GET    /estado
//! POST   /pausa {minutos}      DELETE /pausa
//! GET    /avisos?cliente=X     SSE: {"tipo": "suelta", "recurso"} | {"tipo": "cancela", "turno"}
//! POST   /cargado              {cliente, recurso, cargado, pid}
//! POST   /liberar              {recursos: [..] | null}
//! POST   /suelto               {cliente, recursos: [..] | null}
//! ```

use std::collections::HashMap;
use std::convert::Infallible;
use std::pin::Pin;
use std::task::{Context, Poll};
use std::time::Duration;

use axum::{
    Json, Router,
    body::Bytes,
    extract::{Path, Query, State},
    http::{HeaderMap, StatusCode, header},
    response::{IntoResponse, Redirect, Response, Sse, sse::Event, sse::KeepAlive},
    routing::{get, post},
};
use klab_core::turnos::Estado;
use serde_json::{Value, json};
use tauri::{AppHandle, Manager};
use tokio::sync::mpsc;

use crate::{App, reparto};

const PUERTO: u16 = 8095;

/// Una copia de pruebas no reparte la gráfica de verdad: solo en el puerto que se le diga.
fn puerto() -> Option<u16> {
    match std::env::var("KLAB_GPU_PORT") {
        Ok(p) => p.parse().ok(),
        Err(_) => (!crate::copia_de_pruebas()).then_some(PUERTO),
    }
}

/// Escucha siempre que el puerto esté libre. Si lo tiene otro (el GPU Swap de antes), el reparto es suyo.
pub fn vigilar(app: AppHandle) {
    let Some(puerto) = puerto() else { return };
    reparto::arrancar(app.clone());
    tauri::async_runtime::spawn(async move {
        let router = router(app.clone());
        loop {
            let cuatro = tokio::net::TcpListener::bind(("0.0.0.0", puerto)).await;
            let seis = tokio::net::TcpListener::bind(("::1", puerto)).await;
            if let (Ok(cuatro), Ok(seis)) = (cuatro, seis) {
                let st = app.state::<App>();
                st.reparto.poner_activo(true, st.datos.dir());
                tokio::select! {
                    _ = axum::serve(cuatro, router.clone()) => {}
                    _ = axum::serve(seis, router.clone()) => {}
                }
                st.reparto.poner_activo(false, st.datos.dir());
            }
            tokio::time::sleep(Duration::from_secs(2)).await;
        }
    });
}

fn router(app: AppHandle) -> Router {
    Router::new()
        .route("/", get(pagina))
        .route("/turno", post(pedir))
        .route("/turno/{id}", get(ver).delete(soltar))
        .route("/turno/{id}/esperar", post(esperar))
        .route("/turno/{id}/renovar", post(renovar))
        .route("/estado", get(estado))
        .route("/pausa", post(pausar).delete(reanudar))
        .route("/avisos", get(avisos))
        .route("/cargado", post(cargado))
        .route("/liberar", post(liberar))
        .route("/suelto", post(suelto))
        .layer(axum::middleware::from_fn_with_state(app.clone(), crate::puerta::por_origen))
        .with_state(app)
}

fn mal(t: impl Into<String>) -> Response {
    (StatusCode::BAD_REQUEST, Json(json!({ "error": t.into() }))).into_response()
}

/// El cuerpo en JSON; vacío vale por `{}`.
fn leer(b: &Bytes) -> Result<Value, Response> {
    if b.is_empty() {
        return Ok(json!({}));
    }
    serde_json::from_slice::<Value>(b).ok().filter(Value::is_object).ok_or_else(|| mal("se esperaba un objeto JSON"))
}

fn textos(v: &Value) -> Option<Vec<String>> {
    v.as_array().map(|l| l.iter().filter_map(Value::as_str).map(str::to_string).collect())
}

fn pid(app: &App, v: &Value) {
    if let (Some(c), Some(p)) = (v["cliente"].as_str(), v["pid"].as_u64()) {
        app.reparto.registrar_pid(app, c, p as u32);
    }
}

fn espera(app: &App, v: &Value, normal: Option<f64>) -> f64 {
    let max = app.reparto.con(|a| a.aj.tiempos.espera_http_s);
    v["espera"].as_f64().or(normal).unwrap_or(max).clamp(0.0, max)
}

fn numero(app: &App, id: &str) -> Result<u64, Response> {
    let n = id.strip_prefix('t').and_then(|n| n.parse().ok());
    n.filter(|n| app.reparto.con(|a| a.turnos.contains_key(n))).ok_or_else(|| (StatusCode::NOT_FOUND, "turno desconocido").into_response())
}

/// Cómo está un turno: 409 si se ha denegado, 410 si ya acabó.
fn responder(app: &App, id: u64) -> Response {
    let (mut d, e) = app.reparto.con(|a| (a.describir(id), a.turnos.get(&id).map(|t| t.estado)));
    let codigo = match e {
        Some(Estado::Denegado) => {
            d["denegado"] = d["motivo"].clone();
            StatusCode::CONFLICT
        }
        Some(e) if !e.acabado() => StatusCode::OK,
        _ => StatusCode::GONE,
    };
    (codigo, Json(d)).into_response()
}

async fn pedir(State(app): State<AppHandle>, b: Bytes) -> Result<Response, Response> {
    let d = leer(&b)?;
    let st = app.state::<App>();
    let cliente = d["cliente"].as_str().unwrap_or_default().to_string();
    // Lo de mirar si hay alguien delante, solo si el programa pide avisar.
    let inactivo = (d["aviso"] == true && !crate::copia_de_pruebas()).then(klab_core::juegos::inactivo_s);
    let necesita = textos(&d["necesita"]).unwrap_or_default();
    let prioridad = d["prioridad"].as_str().unwrap_or("fondo").to_string();
    let segundos = d["segundos_estimados"].as_f64().unwrap_or(60.0);
    let id = match st.reparto.con(|a| a.crear(&cliente, &necesita, &prioridad, segundos, inactivo)) {
        Ok(id) => id,
        Err((409, m)) => return Ok((StatusCode::CONFLICT, Json(json!({ "estado": "denegado", "denegado": m }))).into_response()),
        Err((_, m)) => return Err(mal(m)),
    };
    pid(&st, &d);
    // Puede no estar ya: los acabados se olvidan.
    let estado = st.reparto.con(|a| a.turnos.get(&id).map(|t| t.estado));
    if estado == Some(Estado::Avisando) {
        reparto::avisar(&app, id, &cliente);
    }
    if estado.is_some_and(|e| e.pendiente()) {
        st.reparto.esperar(id, espera(&st, &d, None)).await;
    }
    Ok(responder(&st, id))
}

async fn esperar(State(app): State<AppHandle>, Path(id): Path<String>, b: Bytes) -> Result<Response, Response> {
    let (st, d) = (app.state::<App>(), leer(&b)?);
    let id = numero(&st, &id)?;
    if st.reparto.con(|a| a.turnos.get(&id).is_some_and(|t| t.estado.pendiente())) {
        st.reparto.esperar(id, espera(&st, &d, None)).await;
    }
    Ok(responder(&st, id))
}

/// Renueva y se queda escuchando: así el que tiene el turno se entera al momento de que se le corta.
async fn renovar(State(app): State<AppHandle>, Path(id): Path<String>, b: Bytes) -> Result<Response, Response> {
    let (st, d) = (app.state::<App>(), leer(&b)?);
    let id = numero(&st, &id)?;
    let (activo, ttl) = st.reparto.con(|a| {
        a.renovar(id);
        (a.turnos.get(&id).is_some_and(|t| t.estado == Estado::Activo), a.aj.tiempos.ttl_s)
    });
    let s = espera(&st, &d, Some(0.0)).min(ttl / 2.0);
    if activo && s > 0.0 {
        st.reparto.esperar(id, s).await;
        st.reparto.con(|a| a.renovar(id));
    }
    Ok(responder(&st, id))
}

async fn ver(State(app): State<AppHandle>, Path(id): Path<String>) -> Result<Response, Response> {
    let st = app.state::<App>();
    let id = numero(&st, &id)?;
    Ok(responder(&st, id))
}

async fn soltar(State(app): State<AppHandle>, Path(id): Path<String>) -> Result<Response, Response> {
    let st = app.state::<App>();
    let id = numero(&st, &id)?;
    st.reparto.con(|a| a.soltar(id));
    Ok(StatusCode::NO_CONTENT.into_response())
}

async fn estado(State(app): State<AppHandle>) -> Response {
    let mut v = app.state::<App>().reparto.estado().unwrap_or_default();
    // Aquí, del más viejo al más nuevo, como siempre.
    if let Some(h) = v["historial"].as_array_mut() {
        h.reverse();
    }
    Json(v).into_response()
}

async fn pausar(State(app): State<AppHandle>, b: Bytes) -> Result<Response, Response> {
    let d = leer(&b)?;
    let minutos = match &d["minutos"] {
        Value::Null => None,
        m => Some(m.as_f64().ok_or_else(|| mal("minutos no válidos"))?),
    };
    app.state::<App>().reparto.con(|a| a.pausar(minutos));
    Ok(estado(State(app)).await)
}

async fn reanudar(State(app): State<AppHandle>) -> Response {
    app.state::<App>().reparto.con(|a| a.reanudar());
    estado(State(app)).await
}

async fn cargado(State(app): State<AppHandle>, b: Bytes) -> Result<Response, Response> {
    let (st, d) = (app.state::<App>(), leer(&b)?);
    let (Some(c), Some(r), Some(si)) = (d["cliente"].as_str(), d["recurso"].as_str(), d["cargado"].as_bool()) else { return Err(mal("faltan el cliente, el recurso o «cargado»")) };
    st.reparto.cargado(c, r, si).map_err(mal)?;
    pid(&st, &d);
    Ok(StatusCode::NO_CONTENT.into_response())
}

async fn liberar(State(app): State<AppHandle>, b: Bytes) -> Result<Response, Response> {
    let (st, r) = (app.state::<App>(), textos(&leer(&b)?["recursos"]));
    Ok(Json(json!({ "descargados": st.reparto.liberar(&st, r.as_deref()).await })).into_response())
}

async fn suelto(State(app): State<AppHandle>, b: Bytes) -> Result<Response, Response> {
    let (st, d) = (app.state::<App>(), leer(&b)?);
    let c = d["cliente"].as_str().filter(|c| !c.is_empty()).ok_or_else(|| mal("falta el cliente"))?;
    Ok(Json(json!({ "descargados": st.reparto.suelto(&st, c, textos(&d["recursos"]).as_deref()).await })).into_response())
}

/// El canal de un programa. Se cierra con su conexión.
struct Canal {
    app: AppHandle,
    cliente: String,
    n: u64,
    rx: mpsc::UnboundedReceiver<Value>,
}

impl futures_core::Stream for Canal {
    type Item = Result<Event, Infallible>;
    fn poll_next(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Option<Self::Item>> {
        self.rx.poll_recv(cx).map(|v| v.map(|v| Ok(Event::default().data(v.to_string()))))
    }
}

impl Drop for Canal {
    fn drop(&mut self) {
        self.app.state::<App>().reparto.cerrar_canal(&self.cliente, self.n);
    }
}

async fn avisos(State(app): State<AppHandle>, Query(q): Query<HashMap<String, String>>) -> Result<Response, Response> {
    let cliente = q.get("cliente").filter(|c| !c.is_empty()).ok_or_else(|| mal("falta ?cliente="))?.clone();
    let st = app.state::<App>();
    if let Some(p) = q.get("pid").and_then(|p| p.parse().ok()) {
        st.reparto.registrar_pid(&st, &cliente, p);
    }
    let (n, rx) = st.reparto.abrir_canal(&cliente);
    let canal = Canal { app: app.clone(), cliente, n, rx };
    Ok(Sse::new(canal).keep_alive(KeepAlive::new().interval(Duration::from_secs(10)).text("ping")).into_response())
}

/// Quien abra la página de siempre, a Rendimiento.
async fn pagina(h: HeaderMap) -> Redirect {
    let host = h.get(header::HOST).and_then(|h| h.to_str().ok()).unwrap_or("127.0.0.1");
    Redirect::temporary(&format!("http://{}:{}/#/rendimiento", host.split(':').next().unwrap_or("127.0.0.1"), crate::web::puerto()))
}
