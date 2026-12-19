//! La misma interfaz en el navegador, para la red de casa (y el VPS por WireGuard): se puede hacer lo mismo que en la
//! ventana del PC (decisión del usuario, 2026-12-18).
//!
//! Sin contraseña, como K-Fitness: la red de casa está detrás de CG-NAT y desde fuera se entra por el VPS con
//! Authelia delante. Las órdenes van siempre por POST y en JSON: otra página no puede enviarlas sin permiso del
//! navegador (no hay CORS).

use std::net::Ipv4Addr;

use axum::{
    Json, Router,
    body::Body,
    extract::{DefaultBodyLimit, Path, State},
    http::{StatusCode, header},
    response::{IntoResponse, Response},
    routing::{get, post},
};
use serde_json::Value;
use tauri::{AppHandle, Manager};

/// 7120, junto al 7110 de K-Fitness (el 8090 lo usa el servicio de MSFS 2020 de KobaNet).
pub const PUERTO: u16 = 7120;
/// `frame-src`: las pestañas con la web de cada programa (en este PC, en la red o por KobaNet).
const CSP: &str = "default-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data:; frame-src http: https:";

/// Lo más que puede traer una orden: una imagen del Sandbox, que viaja en base64.
const MAX_ORDEN: usize = 20 << 20;

/// Quién puede enseñar K-Lab dentro de su página. Por un nombre (`home.<dominio>`, desde casa), también el dominio y
/// sus subdominios: KobaNet lo enseña dentro (por el VPS, Caddy ya cambia esto mismo). Por una IP, solo K-Lab.
fn marcos(host: &str) -> String {
    let nombre = host.rsplit_once(':').map_or(host, |(h, _)| h);
    match nombre.split_once('.') {
        Some((_, padre)) if padre.contains('.') && nombre.parse::<std::net::IpAddr>().is_err() => {
            format!("frame-ancestors 'self' https://{padre} https://*.{padre}")
        }
        _ => "frame-ancestors 'self'".into(),
    }
}

/// KLAB_PORT: para una copia de pruebas, con la de verdad abierta.
pub fn puerto() -> u16 {
    std::env::var("KLAB_PORT").ok().and_then(|p| p.parse().ok()).unwrap_or(PUERTO)
}

async fn orden(State(app): State<AppHandle>, Path(orden): Path<String>, Json(args): Json<Value>) -> Response {
    match tokio::task::spawn_blocking(move || crate::ordenes::ejecutar(&app, &orden, &args)).await {
        Ok(Ok(v)) => ([(header::CACHE_CONTROL, "no-store")], Json(v)).into_response(),
        Ok(Err(e)) => (StatusCode::BAD_REQUEST, e).into_response(),
        Err(_) => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    }
}

async fn foto(State(app): State<AppHandle>) -> Response {
    match tokio::task::spawn_blocking(move || app.state::<crate::App>().foto()).await {
        Ok(f) => ([(header::CACHE_CONTROL, "no-store")], Json(f)).into_response(),
        Err(_) => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    }
}

/// Una imagen de un resultado del Sandbox. Su nombre lleva su huella: no cambia nunca.
async fn del_sandbox(State(app): State<AppHandle>, Path((prueba, pasada, nombre)): Path<(String, String, String)>) -> Response {
    match tokio::task::spawn_blocking(move || crate::sandbox::archivo(&app.state::<crate::App>(), &prueba, &pasada, &nombre)).await {
        Ok(Some(b)) => ([(header::CONTENT_TYPE, "image/webp"), (header::CACHE_CONTROL, "private, max-age=31536000, immutable"), (header::X_CONTENT_TYPE_OPTIONS, "nosniff")], b).into_response(),
        _ => StatusCode::NOT_FOUND.into_response(),
    }
}

/// Una imagen de la que parte una prueba de edición.
async fn de_partida(State(app): State<AppHandle>, Path(nombre): Path<String>) -> Response {
    match tokio::task::spawn_blocking(move || crate::sandbox::imagen(&app.state::<crate::App>(), &nombre)).await {
        Ok(Some(b)) => ([(header::CONTENT_TYPE, "image/png"), (header::CACHE_CONTROL, "private, max-age=31536000, immutable"), (header::X_CONTENT_TYPE_OPTIONS, "nosniff")], b).into_response(),
        _ => StatusCode::NOT_FOUND.into_response(),
    }
}

async fn archivo(State(app): State<AppHandle>, partes: axum::http::request::Parts) -> Response {
    let csp = format!("{CSP}; {}", marcos(&crate::pasarela::host_de(&partes)));
    let uri = partes.uri;
    let ruta = if uri.path() == "/" { "/index.html" } else { uri.path() };
    // Los nombres de `assets` cambian con cada versión; lo demás se comprueba siempre.
    let cache = if ruta.starts_with("/assets/") { "max-age=31536000, immutable" } else { "no-cache" };
    match app.asset_resolver().get(ruta.to_string()) {
        // Tauri devuelve `index.html` para lo que no existe.
        Some(a) if ruta == "/index.html" || a.mime_type != "text/html" => Response::builder()
            .header(header::CONTENT_TYPE, a.mime_type)
            .header(header::CACHE_CONTROL, cache)
            .header(header::CONTENT_SECURITY_POLICY, csp)
            .header(header::X_CONTENT_TYPE_OPTIONS, "nosniff")
            .body(Body::from(a.bytes))
            .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response()),
        _ => StatusCode::NOT_FOUND.into_response(),
    }
}

/// Abre el puerto. Se hace antes de crear la ventana, que carga la interfaz desde aquí (ver `main::mostrar`).
pub fn escuchar() -> Option<std::net::TcpListener> {
    let l = std::net::TcpListener::bind((Ipv4Addr::UNSPECIFIED, puerto())).and_then(|l| l.set_nonblocking(true).map(|_| l));
    l.inspect_err(|e| eprintln!("la web no está disponible: {e}")).ok()
}

/// Las rutas de la web, las mismas por HTTP y por el HTTPS de casa (casa.rs).
pub fn router(app: AppHandle) -> Router {
    // Delante: lo que va a `<programa>.<esta dirección>` es la web de ese programa (pasarela.rs).
    Router::new()
        .route("/api/foto", get(foto).post(foto))
        .route("/api/{orden}", post(orden).layer(DefaultBodyLimit::max(MAX_ORDEN)))
        .route("/sandbox/imagenes/{nombre}", get(de_partida))
        .route("/sandbox/{prueba}/{pasada}/{nombre}", get(del_sandbox))
        .fallback(archivo)
        .layer(axum::middleware::from_fn_with_state(app.clone(), crate::pasarela::por_host))
        .with_state(app)
}

pub async fn servir(app: AppHandle, l: std::net::TcpListener) {
    let router = router(app);
    let res = match tokio::net::TcpListener::from_std(l) {
        Ok(l) => axum::serve(l, router).await,
        Err(e) => Err(e),
    };
    if let Err(e) = res {
        eprintln!("la web se ha parado: {e}");
    }
}
