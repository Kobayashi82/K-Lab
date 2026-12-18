//! La web de cada programa a través de K-Lab, para entrar desde fuera de casa por un solo sitio: lo que llega a
//! `<programa>.<dirección de K-Lab>` (`comfyui.lab.<dominio>`, por KobaNet) va a la web de ese programa en este PC.
//! Así esas webs quedan protegidas igual que K-Lab: con Authelia si K-Lab lo tiene en KobaNet, y sin nada si no.
//!
//! Cada web se sirve desde su raíz (no bajo una ruta): ComfyUI, Gradio y los demás no tienen que saber que van detrás
//! de nada. Lo que se cambia en cada petición:
//! - `Host`: el suyo (`127.0.0.1:<puerto>`). ACE Music rechaza cualquier otro («Host not allowed»).
//! - `Origin`: el suyo, pero solo si era el mismo sitio por el que se entró (una página ajena sigue rechazada).
//!   ACE Music y ComfyUI rechazan un `Origin` que no coincida con el `Host`.
//! - `Location` de las respuestas que apuntan a `127.0.0.1:<puerto>`: relativas, para que el navegador siga aquí.
//!
//! Los WebSockets (el progreso de ComfyUI) pasan: se acepta la mejora de los dos lados y se copian los bytes.

use axum::{
    body::Body,
    extract::{Request, State},
    http::{HeaderValue, StatusCode, Uri, header},
    middleware::Next,
    response::{IntoResponse, Response},
};
use hyper_util::rt::TokioIo;
use tauri::{AppHandle, Manager};

/// El programa que pide este `Host`: `<id>.<nombre con punto>` (`comfyui.lab.dominio`), sin el puerto; una IP, no.
fn id_de_host(host: &str) -> Option<String> {
    let nombre = host.rsplit_once(':').filter(|(_, p)| !p.is_empty() && p.chars().all(|c| c.is_ascii_digit())).map_or(host, |(h, _)| h);
    if nombre.parse::<std::net::IpAddr>().is_ok() {
        return None;
    }
    let (id, resto) = nombre.split_once('.')?;
    (!id.is_empty() && resto.contains('.')).then(|| id.to_ascii_lowercase())
}

/// El puerto local de la web de ese programa, si la tiene en este PC.
fn destino(app: &AppHandle, host: &str) -> Option<u16> {
    let web = app.state::<crate::App>().programa(&id_de_host(host)?)?.web?;
    let url: Uri = web.parse().ok()?;
    match url.host()? {
        "127.0.0.1" | "localhost" => url.port_u16().or(Some(80)),
        _ => None,
    }
}

/// El nombre por el que se ha entrado: la cabecera `Host` (HTTP/1.1) o la autoridad de la petición (HTTP/2, que es lo
/// que usa el navegador con el HTTPS de casa: ahí no hay `Host`).
pub fn host_de(req: &axum::http::request::Parts) -> String {
    req.headers
        .get(header::HOST)
        .and_then(|h| h.to_str().ok())
        .map(str::to_string)
        .or_else(|| req.uri.authority().map(|a| a.as_str().to_string()))
        .unwrap_or_default()
}

/// Delante de todo lo demás: lo que va a un programa no llega a K-Lab.
pub async fn por_host(State(app): State<AppHandle>, req: Request, next: Next) -> Response {
    let (partes, cuerpo) = req.into_parts();
    let host = host_de(&partes);
    let req = Request::from_parts(partes, cuerpo);
    match destino(&app, &host) {
        Some(puerto) => pasar(req, &host, puerto).await,
        None => next.run(req).await,
    }
}

pub async fn pasar(mut req: Request, host: &str, puerto: u16) -> Response {
    let suyo = format!("127.0.0.1:{puerto}");
    let conexion = match tokio::net::TcpStream::connect(("127.0.0.1", puerto)).await {
        Ok(c) => c,
        // Apagado: lo que enseña la pestaña de K-Lab (y Caddy, con su página «No responde»).
        Err(_) => return (StatusCode::BAD_GATEWAY, "El programa no está en marcha").into_response(),
    };
    let (mut envio, con) = match hyper::client::conn::http1::Builder::new().handshake(TokioIo::new(conexion)).await {
        Ok(x) => x,
        Err(e) => return (StatusCode::BAD_GATEWAY, format!("No se pudo hablar con el programa: {e}")).into_response(),
    };
    tokio::spawn(async move {
        let _ = con.with_upgrades().await;
    });

    // La petición tal cual, con su ruta, y las cabeceras cambiadas.
    let ruta = req.uri().path_and_query().map_or("/".to_string(), |p| p.to_string());
    *req.uri_mut() = ruta.parse().unwrap_or_else(|_| Uri::from_static("/"));
    // Por el HTTPS de casa llega en HTTP/2; al programa se le habla en HTTP/1.1.
    *req.version_mut() = axum::http::Version::HTTP_11;
    let cab = req.headers_mut();
    if let Ok(v) = HeaderValue::from_str(&suyo) {
        cab.insert(header::HOST, v);
    }
    let mismo_sitio = cab
        .get(header::ORIGIN)
        .and_then(|o| o.to_str().ok())
        .and_then(|o| o.split_once("://").map(|(_, h)| h.eq_ignore_ascii_case(host)))
        .unwrap_or(false);
    if mismo_sitio && let Ok(v) = HeaderValue::from_str(&format!("http://{suyo}")) {
        cab.insert(header::ORIGIN, v);
    }

    // Un WebSocket: las dos mejoras, la de quien pide y la del programa, unidas cuando el programa dice que sí.
    let mejora = req.headers().contains_key(header::UPGRADE);
    let mejora_cliente = mejora.then(|| hyper::upgrade::on(&mut req));
    let mut resp = match envio.send_request(req).await {
        Ok(r) => r,
        Err(e) => return (StatusCode::BAD_GATEWAY, format!("El programa no ha respondido: {e}")).into_response(),
    };
    if resp.status() == StatusCode::SWITCHING_PROTOCOLS
        && let Some(cliente) = mejora_cliente
    {
        let programa = hyper::upgrade::on(&mut resp);
        tokio::spawn(async move {
            if let (Ok(c), Ok(p)) = (cliente.await, programa.await) {
                let _ = tokio::io::copy_bidirectional(&mut TokioIo::new(c), &mut TokioIo::new(p)).await;
            }
        });
    }

    // Las redirecciones a su dirección local, relativas.
    if let Some(l) = resp.headers().get(header::LOCATION).and_then(|l| l.to_str().ok()) {
        for prefijo in [format!("http://{suyo}"), format!("http://localhost:{puerto}")] {
            if let Some(resto) = l.strip_prefix(&prefijo)
                && let Ok(v) = HeaderValue::from_str(if resto.is_empty() { "/" } else { resto })
            {
                resp.headers_mut().insert(header::LOCATION, v);
                break;
            }
        }
    }
    resp.map(Body::new)
}

#[cfg(test)]
mod tests {
    use super::id_de_host;

    #[test]
    fn programa_por_el_host() {
        assert_eq!(id_de_host("comfyui.lab.ejemplo.net").as_deref(), Some("comfyui"));
        assert_eq!(id_de_host("ComfyUI.lab.ejemplo.net:443").as_deref(), Some("comfyui"));
        // K-Lab mismo, la red de casa y este PC: nada.
        assert_eq!(id_de_host("lab.ejemplo.net").as_deref(), Some("lab"));
        assert_eq!(id_de_host("192.168.1.150:7120"), None);
        assert_eq!(id_de_host("127.0.0.1:7120"), None);
        assert_eq!(id_de_host("localhost:7120"), None);
        assert_eq!(id_de_host("ejemplo.net"), None);
    }
}
