//! La misma interfaz en el navegador, para la red de casa (y el VPS por WireGuard): se puede hacer lo mismo que en la
//! ventana del PC (decisión del usuario, 2026-12-18).
//!
//! Sin contraseña, como K-Fitness: la red de casa está detrás de CG-NAT y desde fuera se entra por el VPS con
//! Authelia delante. Las órdenes van siempre por POST y en JSON: otra página no puede enviarlas sin permiso del
//! navegador (no hay CORS), y por un nombre que no sea de K-Lab no se entra (puerta.rs).

use std::net::Ipv4Addr;
use std::sync::{Arc, LazyLock};
use std::time::{Duration, Instant};

use axum::{
    Json, Router,
    body::Body,
    extract::{DefaultBodyLimit, Path, State},
    http::{HeaderMap, StatusCode, header},
    response::{IntoResponse, Response},
    routing::{get, post},
};
use klab_core::apunta;
use parking_lot::Mutex;
use serde_json::Value;
use tauri::{AppHandle, Manager};

use crate::pronta::Pronta;

/// 7120, junto al 7110 de K-Fitness (el 8090 lo usa el servicio de MSFS 2020 de KobaNet).
pub const PUERTO: u16 = 7120;
/// `frame-src`: las pestañas con la web de cada programa (en este PC, en la red o por KobaNet).
const CSP: &str = "default-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data:; frame-src http: https:";

/// Lo más que puede traer una orden: una imagen o un audio del Sandbox, que viaja en base64.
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

/// Lo que se espera una foto nueva. Con el PC muy cargado puede tardar bastante más: entonces se da la última.
const ESPERA_FOTO: Duration = Duration::from_millis(2500);

async fn foto(State(app): State<AppHandle>) -> Response {
    static FOTOS: LazyLock<Arc<Pronta<Value>>> = LazyLock::new(|| Arc::new(Pronta::new()));
    let (hace, f) = FOTOS.pedir(ESPERA_FOTO, move || crate::aguantar(|| serde_json::to_value(app.state::<crate::App>().foto()).ok()).flatten()).await;
    if !hace.is_zero() {
        // Una vez por minuto como mucho.
        static DICHO: Mutex<Option<Instant>> = Mutex::new(None);
        let mut d = DICHO.lock();
        if d.is_none_or(|t| t.elapsed() > Duration::from_secs(60)) {
            *d = Some(Instant::now());
            apunta!("el PC va muy cargado: medirlo tarda, y se enseña lo de hace {:.0} s", hace.as_secs_f32());
        }
    }
    let mut f = (*f).clone();
    f["hace_s"] = hace.as_secs().into();
    ([(header::CACHE_CONTROL, "no-store")], Json(f)).into_response()
}

/// Una imagen, un vídeo o un audio de un resultado del Sandbox. Su nombre lleva su huella: no cambia nunca.
async fn del_sandbox(State(app): State<AppHandle>, Path((prueba, pasada, nombre)): Path<(String, String, String)>, pide: HeaderMap) -> Response {
    let tipo = match nombre.rsplit('.').next() {
        Some("mp4") => "video/mp4",
        Some("wav") => "audio/wav",
        Some("flac") => "audio/flac",
        _ => "image/webp",
    };
    let Ok(Some(b)) = tokio::task::spawn_blocking(move || crate::sandbox::archivo(&app.state::<crate::App>(), &prueba, &pasada, &nombre)).await else { return StatusCode::NOT_FOUND.into_response() };
    a_trozos(b, tipo, &pide)
}

/// Un archivo que no cambia nunca, entero o el trozo que se pida.
fn a_trozos(b: Vec<u8>, tipo: &'static str, pide: &HeaderMap) -> Response {
    let cabeceras = [(header::CONTENT_TYPE, tipo), (header::CACHE_CONTROL, "private, max-age=31536000, immutable"), (header::X_CONTENT_TYPE_OPTIONS, "nosniff"), (header::ACCEPT_RANGES, "bytes")];
    // Un trozo: sin esto no se puede mover un vídeo o un audio adelante y atrás, y en un iPhone ni se ve.
    match pide.get(header::RANGE).and_then(|r| r.to_str().ok()).and_then(|r| trozo(r, b.len())) {
        Some((de, a)) => (StatusCode::PARTIAL_CONTENT, cabeceras, [(header::CONTENT_RANGE, format!("bytes {de}-{a}/{}", b.len()))], b[de..=a].to_vec()).into_response(),
        None => (cabeceras, b).into_response(),
    }
}

/// El trozo que pide `Range: bytes=…`, con sus dos extremos. Si no se entiende o son varios, nada: se manda entero.
fn trozo(r: &str, largo: usize) -> Option<(usize, usize)> {
    let (de, a) = r.strip_prefix("bytes=")?.split_once('-')?;
    let ultimo = largo.checked_sub(1)?;
    let (de, a) = match (de, a) {
        ("", n) => (largo.saturating_sub(n.parse().ok()?), ultimo),
        (d, "") => (d.parse().ok()?, ultimo),
        (d, a) => (d.parse().ok()?, a.parse::<usize>().ok()?.min(ultimo)),
    };
    (de <= a).then_some((de, a))
}

/// Una imagen de la que parte una prueba de edición.
async fn de_partida(State(app): State<AppHandle>, Path(nombre): Path<String>) -> Response {
    match tokio::task::spawn_blocking(move || crate::sandbox::imagen(&app.state::<crate::App>(), &nombre)).await {
        Ok(Some(b)) => ([(header::CONTENT_TYPE, "image/png"), (header::CACHE_CONTROL, "private, max-age=31536000, immutable"), (header::X_CONTENT_TYPE_OPTIONS, "nosniff")], b).into_response(),
        _ => StatusCode::NOT_FOUND.into_response(),
    }
}

/// Un audio de una prueba de oír.
async fn audio_de_partida(State(app): State<AppHandle>, Path(nombre): Path<String>, pide: HeaderMap) -> Response {
    match tokio::task::spawn_blocking(move || crate::sandbox::audio(&app.state::<crate::App>(), &nombre)).await {
        Ok(Some(b)) => a_trozos(b, "audio/wav", &pide),
        _ => StatusCode::NOT_FOUND.into_response(),
    }
}

/// La app de Android, para instalarla desde el móvil.
async fn app_android(State(app): State<AppHandle>) -> Response {
    match tokio::task::spawn_blocking(move || std::fs::read(app.state::<crate::App>().datos.dir().join("android").join("K-Lab.apk"))).await {
        Ok(Ok(b)) => ([(header::CONTENT_TYPE, "application/vnd.android.package-archive"), (header::CONTENT_DISPOSITION, "attachment; filename=\"K-Lab.apk\""), (header::CACHE_CONTROL, "no-cache"), (header::X_CONTENT_TYPE_OPTIONS, "nosniff")], b).into_response(),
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
pub fn escuchar() -> std::io::Result<std::net::TcpListener> {
    std::net::TcpListener::bind((Ipv4Addr::UNSPECIFIED, puerto())).and_then(|l| l.set_nonblocking(true).map(|_| l))
}

/// Las rutas de la web, las mismas por HTTP y por el HTTPS de casa (casa.rs).
pub fn router(app: AppHandle) -> Router {
    // Delante: lo que va a `<programa>.<esta dirección>` es la web de ese programa (pasarela.rs).
    Router::new()
        .route("/api/foto", get(foto).post(foto))
        .route("/api/{orden}", post(orden).layer(DefaultBodyLimit::max(MAX_ORDEN)))
        .route("/app/K-Lab.apk", get(app_android))
        .route("/sandbox/imagenes/{nombre}", get(de_partida))
        .route("/sandbox/audios/{nombre}", get(audio_de_partida))
        .route("/sandbox/{prueba}/{pasada}/{nombre}", get(del_sandbox))
        .fallback(archivo)
        .layer(axum::middleware::from_fn_with_state(app.clone(), crate::pasarela::por_host))
        .with_state(app)
}

pub async fn servir(app: AppHandle, l: std::net::TcpListener) {
    let router = router(app.clone()).layer(axum::middleware::from_fn_with_state(app, crate::puerta::por_nombre));
    let res = match tokio::net::TcpListener::from_std(l) {
        Ok(l) => axum::serve(l, router).await,
        Err(e) => Err(e),
    };
    if let Err(e) = res {
        apunta!("la web se ha parado: {e}");
    }
}

#[cfg(test)]
mod tests {
    use super::trozo;

    #[test]
    fn trozos_de_un_archivo() {
        assert_eq!((trozo("bytes=0-", 10), trozo("bytes=2-4", 10), trozo("bytes=8-99", 10), trozo("bytes=-3", 10)), (Some((0, 9)), Some((2, 4)), Some((8, 9)), Some((7, 9))));
        assert!(["bytes=10-", "bytes=5-2", "bytes=0-1,3-4", "x"].iter().all(|r| trozo(r, 10).is_none()) && trozo("bytes=0-", 0).is_none());
    }
}
