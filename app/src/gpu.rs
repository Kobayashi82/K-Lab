//! GPU Swap (127.0.0.1:8095): su estado para enseñarlo (gráfica, RAM, lo que ocupa cada programa, turnos) y la pausa.
//! Hasta la fase 5, en que pasa a estar dentro de K-Lab, se le habla por su API.

use std::time::Duration;

use anyhow::{Context, Result};
use serde_json::{Value, json};

const URL: &str = "http://127.0.0.1:8095";

fn agente() -> ureq::Agent {
    ureq::Agent::config_builder().timeout_global(Some(Duration::from_millis(1500))).http_status_as_error(false).build().into()
}

/// Su estado, con el historial recortado a lo último. `None` si no está en marcha.
pub fn estado() -> Option<Value> {
    let mut v: Value = agente().get(&format!("{URL}/estado")).call().ok()?.body_mut().read_json().ok()?;
    if let Some(h) = v.get_mut("historial").and_then(Value::as_array_mut) {
        let n = h.len();
        h.drain(..n.saturating_sub(25));
        h.reverse();
    }
    Some(v)
}

/// Pausa (sin `minutos`, hasta reanudar) o reanuda.
pub fn pausa(poner: bool, minutos: Option<u32>) -> Result<()> {
    let a = agente();
    let url = format!("{URL}/pausa");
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
