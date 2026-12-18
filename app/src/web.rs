//! La misma interfaz en el navegador, servida desde el PC para la red de casa (y el VPS por WireGuard).
//!
//! Solo enseña: arrancar, cerrar o cambiar cosas va únicamente por la ventana del PC (comandos de Tauri). Por eso aquí
//! no hay más que `GET`.

use std::net::Ipv4Addr;

use axum::{
    Json, Router,
    body::Body,
    extract::State,
    http::{StatusCode, Uri, header},
    response::{IntoResponse, Response},
    routing::get,
};
use tauri::{AppHandle, Manager};

pub const PUERTO: u16 = 8090;
const CSP: &str = "default-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data:; frame-ancestors 'self'";

async fn foto(State(app): State<AppHandle>) -> Response {
    match tokio::task::spawn_blocking(move || app.state::<crate::App>().foto()).await {
        Ok(f) => ([(header::CACHE_CONTROL, "no-store")], Json(f)).into_response(),
        Err(_) => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    }
}

async fn archivo(State(app): State<AppHandle>, uri: Uri) -> Response {
    let ruta = if uri.path() == "/" { "/index.html" } else { uri.path() };
    // Los nombres de `assets` cambian con cada versión; lo demás se comprueba siempre.
    let cache = if ruta.starts_with("/assets/") { "max-age=31536000, immutable" } else { "no-cache" };
    match app.asset_resolver().get(ruta.to_string()) {
        // Tauri devuelve `index.html` para lo que no existe.
        Some(a) if ruta == "/index.html" || a.mime_type != "text/html" => Response::builder()
            .header(header::CONTENT_TYPE, a.mime_type)
            .header(header::CACHE_CONTROL, cache)
            .header(header::CONTENT_SECURITY_POLICY, CSP)
            .header(header::X_CONTENT_TYPE_OPTIONS, "nosniff")
            .body(Body::from(a.bytes))
            .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response()),
        _ => StatusCode::NOT_FOUND.into_response(),
    }
}

pub async fn servir(app: AppHandle) {
    let router = Router::new().route("/api/foto", get(foto)).fallback(archivo).with_state(app);
    // KLAB_PORT: para una copia de pruebas, con la de verdad abierta.
    let puerto = std::env::var("KLAB_PORT").ok().and_then(|p| p.parse().ok()).unwrap_or(PUERTO);
    let res = match tokio::net::TcpListener::bind((Ipv4Addr::UNSPECIFIED, puerto)).await {
        Ok(l) => axum::serve(l, router).await,
        Err(e) => Err(e),
    };
    if let Err(e) = res {
        eprintln!("la web no está disponible: {e}");
    }
}
