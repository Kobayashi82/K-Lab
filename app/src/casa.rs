//! K-Lab por HTTPS en casa: `https://home.<dominio>` y `https://<programa>.home.<dominio>`, que el DNS público manda a
//! la IP de este PC en la red de casa. Así KobaNet, abierto desde casa, enseña K-Lab dentro de su página (que va por
//! HTTPS) sin pasar por el VPS, y las webs de los programas tienen HTTPS (el micrófono, por ejemplo, solo se da ahí).
//!
//! El certificado (`home.<dominio>` y `*.home.<dominio>`) lo pide y renueva el VPS (acme.sh, reto DNS por la API de
//! Namecheap) y lo deja en `~/klab-tls` de su usuario; K-Lab lo trae por SSH al arrancar y cada pocas horas, lo guarda
//! en `datos/tls` y lo cambia en caliente. Sin certificado no hay HTTPS, y lo demás sigue igual; se vuelve a probar cada
//! rato, que al arrancar con Windows puede que aún no haya red.
//!
//! Lo que llega por aquí lo atiende el mismo router que la web (y su pasarela a los programas).

use std::{
    net::{Ipv4Addr, TcpListener},
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
    process::Command,
    time::Duration,
};

use anyhow::{Context, Result, ensure};
use axum::Router;
use axum_server::tls_rustls::RustlsConfig;
use base64::{Engine, engine::general_purpose::STANDARD};
use klab_core::{apunta, avisos, guardado};

use crate::novedades::ahora;

/// 443: el de HTTPS, para que las direcciones no lleven puerto. `KLAB_HTTPS_PORT` lo cambia.
pub const PUERTO: u16 = 443;
/// Dónde está el certificado: `ssh <SSH_HOST> cat <SSH_RUTA>/{fullchain,key}.pem` (el alias de `~/.ssh/config`).
const SSH_HOST: &str = "VPS";
const SSH_RUTA: &str = "klab-tls";
/// Cada cuánto se mira si el VPS lo ha renovado (lo renueva unas semanas antes de que caduque).
const CADA: Duration = Duration::from_secs(6 * 3600);
/// Y cuando no se ha podido.
const REPETIR: Duration = Duration::from_secs(600);
const PUERTO_OCUPADO: Duration = Duration::from_secs(30);
/// El VPS lo renueva un mes antes de que caduque: con menos de esto, algo le pasa.
const AVISAR_DIAS: f64 = 14.0;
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
fn leer_remoto(nombre: &str) -> Result<Vec<u8>> {
    let salida = Command::new("ssh")
        // Si la red se corta a mitad, no se queda esperando.
        .args(["-o", "BatchMode=yes", "-o", "ConnectTimeout=15", "-o", "ServerAliveInterval=10", "-o", "ServerAliveCountMax=3"])
        .args([SSH_HOST, &format!("cat {SSH_RUTA}/{nombre}")])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .context("no se puede usar ssh")?;
    let dicho = String::from_utf8_lossy(&salida.stderr);
    ensure!(salida.status.success() && salida.stdout.starts_with(b"-----BEGIN "), "ssh {SSH_HOST}: {}", dicho.trim().lines().last().unwrap_or("no ha dado el certificado"));
    Ok(salida.stdout)
}

/// Trae el certificado del VPS. `true` si ha cambiado (o no estaba).
fn traer(a: &Archivos) -> Result<bool> {
    let (cadena, clave) = (leer_remoto("fullchain.pem")?, leer_remoto("key.pem")?);
    let igual = |f: &Path, b: &[u8]| std::fs::read(f).is_ok_and(|x| x == b);
    if igual(&a.cadena, &cadena) && igual(&a.clave, &clave) {
        return Ok(false);
    }
    guardado::escribir_bytes(&a.clave, &clave)?;
    guardado::escribir_bytes(&a.cadena, &cadena)?;
    Ok(true)
}

/// Cuándo caduca el primer certificado de un PEM, en segundos Unix.
fn caduca(pem: &str) -> Option<f64> {
    use windows::Win32::Security::Cryptography::{CertCreateCertificateContext, CertFreeCertificateContext, X509_ASN_ENCODING};
    let b64: String = pem.split_once("-----BEGIN CERTIFICATE-----")?.1.split_once("-----END")?.0.split_whitespace().collect();
    let der = STANDARD.decode(b64).ok()?;
    // SAFETY: Windows copia lo que se le da; lo que devuelve no es nulo, se lee antes de soltarlo y se suelta una vez.
    let t = unsafe {
        let c = CertCreateCertificateContext(X509_ASN_ENCODING, &der);
        if c.is_null() {
            return None;
        }
        let t = (*(*c).pCertInfo).NotAfter;
        let _ = CertFreeCertificateContext(Some(c));
        t
    };
    // De los intervalos de 100 ns desde 1601 a los segundos desde 1970.
    Some(((u64::from(t.dwHighDateTime) << 32) | u64::from(t.dwLowDateTime)) as f64 / 1e7 - 11_644_473_600.0)
}

/// Si al certificado le queda poco, es que en el VPS ha dejado de renovarse.
fn avisar_si_caduca(a: &Archivos) {
    let dias = std::fs::read_to_string(&a.cadena).ok().and_then(|p| caduca(&p)).map(|c| (c - ahora()) / 86_400.0);
    avisos::poner(
        "certificado",
        dias.filter(|d| *d < AVISAR_DIAS).map(|d| {
            let cuando = if d < 0.0 { "ha caducado".to_string() } else { format!("caduca en {} días", d.ceil()) };
            format!("El certificado del HTTPS de casa {cuando}: el VPS no lo ha renovado.")
        }),
    );
}

/// Arranca el HTTPS de casa en cuanto haya certificado y lo mantiene al día.
pub fn servir(datos: PathBuf, router: Router) {
    // ring y no aws-lc-rs (el de por defecto), que en Windows necesita CMake y NASM para compilar.
    #[allow(deprecated)]
    let _ = rustls::crypto::ring::default_provider().install_default();
    std::thread::spawn(move || {
        let a = archivos(&datos);
        let mut dicho = String::new();
        // Lo que falla, una vez y no a cada intento.
        let mut mirar = move |a: &Archivos| {
            let r = traer(a);
            let mal = r.as_ref().err().map(|e| format!("{e:#}")).unwrap_or_default();
            if !mal.is_empty() && mal != dicho {
                apunta!("https de casa: no se ha podido traer el certificado: {mal}");
            }
            dicho = mal;
            r
        };
        let mut r = mirar(&a);
        while !a.cadena.is_file() || !a.clave.is_file() {
            std::thread::sleep(REPETIR);
            r = mirar(&a);
        }
        avisar_si_caduca(&a);
        let rt = match tokio::runtime::Builder::new_multi_thread().worker_threads(1).enable_all().build() {
            Ok(rt) => rt,
            Err(e) => return apunta!("https de casa: {e}"),
        };
        let config = loop {
            match rt.block_on(RustlsConfig::from_pem_file(&a.cadena, &a.clave)) {
                Ok(c) => break c,
                Err(e) => {
                    avisos::poner("certificado", Some(format!("El certificado del HTTPS de casa no vale: {e}")));
                    std::thread::sleep(REPETIR);
                    r = mirar(&a);
                }
            }
        };
        let servido = config.clone();
        rt.spawn(async move {
            loop {
                let r = match TcpListener::bind((Ipv4Addr::UNSPECIFIED, puerto())).and_then(|l| l.set_nonblocking(true).map(|()| l)).and_then(|l| axum_server::from_tcp_rustls(l, servido.clone())) {
                    Ok(s) => {
                        avisos::poner("https", None);
                        s.serve(router.clone().into_make_service()).await
                    }
                    Err(e) => Err(e),
                };
                if let Err(e) = r {
                    avisos::poner("https", Some(format!("No hay HTTPS de casa: el puerto {} no se puede usar ({e}). Se sigue probando.", puerto())));
                }
                tokio::time::sleep(PUERTO_OCUPADO).await;
            }
        });
        // Al día: si el VPS lo ha renovado, se cambia sin cortar nada.
        loop {
            std::thread::sleep(if r.is_ok() { CADA } else { REPETIR });
            r = mirar(&a);
            if matches!(r, Ok(true))
                && let Err(e) = rt.block_on(config.reload_from_pem_file(&a.cadena, &a.clave))
            {
                apunta!("https de casa: no se ha podido cambiar el certificado: {e}");
            }
            avisar_si_caduca(&a);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cuando_caduca() {
        // Uno de prueba, de `prueba.ejemplo.net`, hasta el 2 de enero de 2030 a las 03:04:05.
        assert_eq!(caduca(include_str!("../pruebas/certificado.pem")), Some(1_893_553_445.0));
        assert_eq!(caduca("-----BEGIN CERTIFICATE-----\nAAAA\n-----END CERTIFICATE-----"), None);
        assert_eq!(caduca("nada"), None);
    }
}
