//! K-Lab por HTTPS en casa: `https://home.<dominio>` y `https://<programa>.home.<dominio>`, que el DNS público manda a
//! la IP de este PC en la red de casa. Así KobaNet, abierto desde casa, enseña K-Lab dentro de su página (que va por
//! HTTPS) sin pasar por el VPS, y las webs de los programas tienen HTTPS (el micrófono, por ejemplo, solo se da ahí).
//!
//! El certificado (`home.<dominio>` y `*.home.<dominio>`) lo pide y renueva el VPS (acme.sh, reto DNS por la API de
//! Namecheap) y lo deja en `~/klab-tls` de su usuario; K-Lab lo trae por SSH al arrancar y cada pocas horas, lo guarda
//! en `datos/tls` y lo cambia en caliente. Sin certificado, no hay HTTPS: lo demás sigue igual.
//!
//! Lo que llega por aquí lo atiende el mismo router que la web (y su pasarela a los programas).

use std::{
    net::{Ipv4Addr, SocketAddr},
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
    process::Command,
    time::Duration,
};

use axum::Router;
use axum_server::tls_rustls::RustlsConfig;

/// 443: el de HTTPS, para que las direcciones no lleven puerto. `KLAB_HTTPS_PORT` lo cambia.
pub const PUERTO: u16 = 443;
/// Dónde está el certificado: `ssh <SSH_HOST> cat <SSH_RUTA>/{fullchain,key}.pem` (el alias de `~/.ssh/config`).
const SSH_HOST: &str = "VPS";
const SSH_RUTA: &str = "klab-tls";
/// Cada cuánto se mira si el VPS lo ha renovado (lo renueva unas semanas antes de que caduque).
const CADA: Duration = Duration::from_secs(6 * 3600);
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

pub fn puerto() -> u16 {
    std::env::var("KLAB_HTTPS_PORT").ok().and_then(|p| p.parse().ok()).unwrap_or(PUERTO)
}

struct Archivos {
    cadena: PathBuf,
    clave: PathBuf,
}

fn archivos(datos: &Path) -> Archivos {
    let dir = datos.join("tls");
    Archivos { cadena: dir.join("fullchain.pem"), clave: dir.join("key.pem") }
}

/// Un archivo del VPS por SSH, sin ventana; solo si parece un PEM.
fn leer_remoto(nombre: &str) -> Option<Vec<u8>> {
    let salida = Command::new("ssh")
        .args(["-o", "BatchMode=yes", "-o", "ConnectTimeout=15", SSH_HOST, &format!("cat {SSH_RUTA}/{nombre}")])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .ok()?;
    (salida.status.success() && salida.stdout.starts_with(b"-----BEGIN ")).then_some(salida.stdout)
}

/// Trae el certificado del VPS. `true` si ha cambiado (o no estaba).
fn traer(a: &Archivos) -> bool {
    let (Some(cadena), Some(clave)) = (leer_remoto("fullchain.pem"), leer_remoto("key.pem")) else {
        eprintln!("https de casa: no se pudo traer el certificado del VPS (ssh {SSH_HOST})");
        return false;
    };
    if std::fs::read(&a.cadena).ok().as_deref() == Some(&cadena[..]) && std::fs::read(&a.clave).ok().as_deref() == Some(&clave[..]) {
        return false;
    }
    let escrito = a.cadena.parent().map_or(Ok(()), std::fs::create_dir_all).and_then(|_| std::fs::write(&a.clave, &clave)).and_then(|_| std::fs::write(&a.cadena, &cadena));
    match escrito {
        Ok(()) => true,
        Err(e) => {
            eprintln!("https de casa: no se pudo guardar el certificado: {e}");
            false
        }
    }
}

/// Arranca el HTTPS de casa si hay certificado (o se puede traer) y lo mantiene al día.
pub fn servir(datos: PathBuf, router: Router) {
    // ring y no aws-lc-rs (el de por defecto), que en Windows necesita CMake y NASM para compilar.
    #[allow(deprecated)]
    let _ = rustls::crypto::ring::default_provider().install_default();
    std::thread::spawn(move || {
        let a = archivos(&datos);
        traer(&a);
        if !a.cadena.is_file() || !a.clave.is_file() {
            eprintln!("https de casa: sin certificado; solo HTTP");
            return;
        }
        let rt = match tokio::runtime::Builder::new_current_thread().enable_all().build() {
            Ok(rt) => rt,
            Err(e) => return eprintln!("https de casa: {e}"),
        };
        rt.block_on(async move {
            let config = match RustlsConfig::from_pem_file(&a.cadena, &a.clave).await {
                Ok(c) => c,
                Err(e) => return eprintln!("https de casa: certificado no válido: {e}"),
            };
            // Al día: si el VPS lo ha renovado, se cambia sin cortar nada.
            let al_dia = config.clone();
            tokio::spawn(async move {
                loop {
                    tokio::time::sleep(CADA).await;
                    let a = archivos(&datos);
                    let cambiado = tokio::task::spawn_blocking(move || traer(&a)).await.unwrap_or(false);
                    let a = archivos(&datos);
                    if cambiado && let Err(e) = al_dia.reload_from_pem_file(&a.cadena, &a.clave).await {
                        eprintln!("https de casa: no se pudo cambiar el certificado: {e}");
                    }
                }
            });
            let direccion = SocketAddr::from((Ipv4Addr::UNSPECIFIED, puerto()));
            if let Err(e) = axum_server::bind_rustls(direccion, config).serve(router.into_make_service()).await {
                eprintln!("https de casa: {e}");
            }
        });
    });
}
