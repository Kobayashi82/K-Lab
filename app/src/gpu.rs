//! GPU Swap (127.0.0.1:8095): su estado para enseñarlo (gráfica, RAM, lo que ocupa cada programa, turnos) y la pausa.
//! Hasta la fase 5, en que pasa a estar dentro de K-Lab, se le habla por su API.

use std::time::Duration;

use anyhow::{Context, Result};
use serde_json::{Value, json};

/// `KLAB_GPU_SWAP`: otro, para pruebas.
fn url() -> &'static str {
    static URL: std::sync::LazyLock<String> = std::sync::LazyLock::new(|| std::env::var("KLAB_GPU_SWAP").unwrap_or_else(|_| "http://127.0.0.1:8095".into()));
    &URL
}

fn agente_de(segundos: u64) -> ureq::Agent {
    ureq::Agent::config_builder().timeout_global(Some(Duration::from_secs(segundos))).http_status_as_error(false).build().into()
}

/// Un GET que responde JSON.
pub fn leer_de(direccion: &str) -> Option<Value> {
    agente_de(2).get(direccion).call().ok()?.body_mut().read_json().ok()
}

/// Lo mismo, de GPU Swap. Antes se mira si escucha: conectar a un puerto cerrado tarda en Windows.
pub fn leer(ruta: &str) -> Option<Value> {
    let puerto = url().rsplit(':').next()?.parse().ok()?;
    klab_core::estado::puertos_en_escucha().contains(&puerto).then(|| leer_de(&format!("{}{ruta}", url()))).flatten()
}

/// Un POST a GPU Swap que puede tardar (espera a que cambie el turno).
pub fn enviar(ruta: &str, cuerpo: &Value) -> Option<Value> {
    agente_de(30).post(&format!("{}{ruta}", url())).send_json(cuerpo).ok()?.body_mut().read_json().ok()
}

/// Un POST sin cuerpo; falla si no responde bien.
pub fn enviar_a(direccion: &str) -> Result<()> {
    let r = agente_de(30).post(direccion).send_empty()?;
    anyhow::ensure!(r.status().is_success(), "ha respondido {}", r.status());
    Ok(())
}

pub fn quitar(ruta: &str) {
    let _ = agente_de(5).delete(&format!("{}{ruta}", url())).call();
}

fn agente() -> ureq::Agent {
    ureq::Agent::config_builder().timeout_global(Some(Duration::from_millis(1500))).http_status_as_error(false).build().into()
}

/// Su estado, con el historial del más nuevo al más viejo (GPU Swap guarda los 50 últimos). `None` si no está en marcha.
pub fn estado() -> Option<Value> {
    let mut v: Value = agente().get(&format!("{}/estado", url())).call().ok()?.body_mut().read_json().ok()?;
    if let Some(h) = v.get_mut("historial").and_then(Value::as_array_mut) {
        h.reverse();
    }
    Some(v)
}

/// Pausa (sin `minutos`, hasta reanudar) o reanuda.
pub fn pausa(poner: bool, minutos: Option<u32>) -> Result<()> {
    let a = agente();
    let url = format!("{}/pausa", url());
    let r = if poner {
        let cuerpo = minutos.map_or_else(|| json!({}), |m| json!({ "minutos": m }));
        a.post(&url).send_json(cuerpo)
    } else {
        a.delete(&url).call()
    }
    .context("GPU Swap no responde")?;
    anyhow::ensure!(r.status().is_success(), "GPU Swap ha dicho {}", r.status());
    Ok(())
}
