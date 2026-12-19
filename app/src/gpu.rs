//! Peticiones cortas a los motores de este PC (Llama-Swap, ComfyUI).

use std::time::Duration;

use anyhow::Result;
use serde_json::Value;

fn agente(segundos: u64) -> ureq::Agent {
    ureq::Agent::config_builder().timeout_global(Some(Duration::from_secs(segundos))).http_status_as_error(false).build().into()
}

/// Un GET que responde JSON.
pub fn leer_de(direccion: &str) -> Option<Value> {
    agente(3).get(direccion).call().ok()?.body_mut().read_json().ok()
}

/// Un POST; falla si no responde bien.
pub fn enviar_a(direccion: &str, cuerpo: Option<Value>) -> Result<()> {
    enviar_a_en(direccion, cuerpo, 15)
}

/// Lo mismo, esperando como mucho estos segundos.
pub fn enviar_a_en(direccion: &str, cuerpo: Option<Value>, segundos: u64) -> Result<()> {
    let p = agente(segundos).post(direccion);
    let r = match cuerpo {
        Some(c) => p.send_json(c)?,
        None => p.send_empty()?,
    };
    anyhow::ensure!(r.status().is_success(), "ha respondido {}", r.status());
    Ok(())
}
