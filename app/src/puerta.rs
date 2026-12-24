//! Quién puede hablar con K-Lab desde un navegador. K-Lab no pide contraseña en la red de casa (decisión del usuario), así
//! que hay que evitar que una página cualquiera, abierta en este PC o en el móvil, le dé órdenes por detrás:
//!
//! - La web solo atiende por los nombres que son suyos: una IP, `localhost`, un nombre de la red de casa y la dirección de
//!   fuera que esté puesta en Ajustes. Si no, una página podría hacer que su dominio apuntara a este PC y pasar por K-Lab.
//! - Los turnos (8095) y los modelos (8082) rechazan lo que manda la página de otro sitio. Los programas no llevan `Origin`:
//!   a ellos no les afecta.
//!
//! Por el HTTPS de casa no hace falta mirar el nombre: con uno que no sea el del certificado, el navegador no entra.

use axum::{
    extract::{Request, State},
    http::{HeaderMap, StatusCode, Uri, header},
    middleware::Next,
    response::{IntoResponse, Response},
};
use klab_core::avisos;
use tauri::{AppHandle, Manager};

/// Solo existen dentro de una red.
const DE_CASA: &[&str] = &["localhost", "local", "lan", "home", "internal", "home.arpa"];

/// El nombre de `Host`, sin el puerto ni los corchetes de IPv6.
fn sin_puerto(host: &str) -> &str {
    if let Some(v6) = host.strip_prefix('[') {
        return v6.split(']').next().unwrap_or(v6);
    }
    host.rsplit_once(':').map_or(host, |(h, p)| if p.chars().all(|c| c.is_ascii_digit()) { h } else { host })
}

/// Si `host` es `nombre` o algo de `nombre`.
fn de(host: &str, nombre: &str) -> bool {
    host.strip_suffix(nombre).is_some_and(|r| r.is_empty() || r.ends_with('.'))
}

/// Si es un nombre por el que se entra a K-Lab. `remota`: la dirección de fuera, si está puesta.
fn nuestro(host: &str, remota: Option<&str>) -> bool {
    let h = sin_puerto(host).trim_end_matches('.').to_ascii_lowercase();
    // Sin puntos no puede ser de internet.
    if h.parse::<std::net::IpAddr>().is_ok() || !h.contains('.') || DE_CASA.iter().any(|x| de(&h, x)) {
        return true;
    }
    let Some(r) = remota.and_then(|r| r.parse::<Uri>().ok()).and_then(|u| u.host().map(str::to_ascii_lowercase)) else { return false };
    // Y `home.<dominio>`, el de casa (casa.rs).
    de(&h, &r) || r.split_once('.').is_some_and(|(_, padre)| padre.contains('.') && de(&h, &format!("home.{padre}")))
}

fn remota(app: &AppHandle) -> Option<String> {
    app.state::<crate::App>().datos.preferencias().remota
}

/// Delante de la web: por un nombre que no es suyo, no se entra.
pub async fn por_nombre(State(app): State<AppHandle>, req: Request, next: Next) -> Response {
    let (partes, cuerpo) = req.into_parts();
    let host = crate::pasarela::host_de(&partes);
    if nuestro(&host, None) || nuestro(&host, remota(&app).as_deref()) {
        return next.run(Request::from_parts(partes, cuerpo)).await;
    }
    let nombre: String = sin_puerto(&host).chars().filter(|c| !c.is_control()).take(80).collect();
    avisos::poner("web", Some(format!("Han entrado por «{nombre}», que no es una dirección de K-Lab, y no se ha atendido. Si es tuya, ponla en Ajustes como dirección desde fuera.")));
    (StatusCode::FORBIDDEN, "K-Lab no atiende por esta dirección. Si es suya, ponla en Ajustes, en la dirección desde fuera de casa (entrando por http://127.0.0.1 en su PC).").into_response()
}

/// Si lo manda la página de otro sitio.
fn de_otro_sitio(h: &HeaderMap, remota: impl FnOnce() -> Option<String>) -> bool {
    let txt = |k: &str| h.get(k).and_then(|v| v.to_str().ok());
    match txt(header::ORIGIN.as_str()) {
        // Desde un marco aislado o un archivo: no se sabe de quién es.
        Some("null") => true,
        // Las de una aplicación (`vscode-webview://`, `app://`) no son páginas de internet.
        Some(o) => match o.strip_prefix("https://").or_else(|| o.strip_prefix("http://")) {
            Some(host) => !nuestro(host, None) && !nuestro(host, remota().as_deref()),
            None => false,
        },
        // Sin él, solo lo que se pide como una imagen o un guion: abrir la página sí vale.
        None => txt("sec-fetch-site") == Some("cross-site") && txt("sec-fetch-mode") != Some("navigate"),
    }
}

/// Delante de los turnos y de los modelos.
pub async fn por_origen(State(app): State<AppHandle>, req: Request, next: Next) -> Response {
    if de_otro_sitio(req.headers(), || remota(&app)) {
        let o: String = req.headers().get(header::ORIGIN).and_then(|o| o.to_str().ok()).unwrap_or("otro sitio").chars().take(80).collect();
        klab_core::apunta!("rechazado lo que ha mandado una página de {o}: {} {}", req.method(), req.uri().path());
        return (StatusCode::FORBIDDEN, "K-Lab no atiende lo que manda la página de otro sitio.").into_response();
    }
    next.run(req).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn los_nombres_de_klab() {
        let r = Some("https://lab.ejemplo.net");
        for h in ["127.0.0.1:7120", "[::1]:7120", "192.168.1.5", "localhost:7120", "mi-pc:7120", "mi-pc.local", "", "lab.ejemplo.net", "comfyui.lab.ejemplo.net:443", "LAB.ejemplo.net.", "home.ejemplo.net", "comfyui.home.ejemplo.net"] {
            assert!(nuestro(h, r), "{h}");
        }
        for h in ["malo.com", "ejemplo.net", "otra.ejemplo.net", "malolab.ejemplo.net", "lab.ejemplo.net.malo.com", "127.0.0.1.malo.com", "milocal"].iter().filter(|h| h.contains('.')) {
            assert!(!nuestro(h, r), "{h}");
        }
        assert!(!nuestro("lab.ejemplo.net", None) && !nuestro("home.net", Some("https://klab.net")));
    }

    #[test]
    fn las_paginas_de_otro_sitio() {
        let con = |l: &[(&'static str, &str)]| de_otro_sitio(&l.iter().map(|(k, v)| (k.parse::<header::HeaderName>().unwrap(), v.parse().unwrap())).collect(), || Some("https://lab.ejemplo.net".into()));
        // Un programa, la propia web y una aplicación.
        assert!(!con(&[]) && !con(&[("origin", "http://127.0.0.1:7120")]) && !con(&[("origin", "https://comfyui.lab.ejemplo.net")]) && !con(&[("origin", "vscode-webview://x")]));
        assert!(!con(&[("sec-fetch-site", "cross-site"), ("sec-fetch-mode", "navigate")]) && !con(&[("sec-fetch-site", "same-site")]));
        assert!(con(&[("origin", "https://malo.com")]) && con(&[("origin", "null")]) && con(&[("sec-fetch-site", "cross-site"), ("sec-fetch-mode", "no-cors")]));
    }
}
