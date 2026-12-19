//! Abrir y cerrar cosas desde fuera de la ventana, para un atajo o para K-Desktop:
//!
//!   K-Lab <nombre> [--temporal[=minutos] | --fijo] [--cerrar | --alternar]
//!
//! El nombre es el de un programa («radio-slop», «Radio Slop») o el de un modelo de Llama-Swap (o su alias). Un programa se
//! queda abierto, como todo lo que abre el usuario; con `--temporal`, se cierra tras un rato sin uso (reposo.rs). Un modelo se
//! descarga a su hora; con `--fijo`, no. No abre la ventana: si algo no puede ser, lo dice una notificación.

use std::time::Duration;

use klab_core::Programa;
use serde_json::json;
use tauri::{AppHandle, Manager};

use crate::{App, gpu, llm, notificar, ordenes, reposo};

#[derive(Clone, Copy, Debug, PartialEq)]
enum Que {
    Abrir,
    Cerrar,
    Alternar,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Comando {
    nombre: String,
    que: Que,
    /// Con los minutos que se digan o, sin ellos, los de siempre.
    temporal: Option<Option<u32>>,
    fijo: bool,
}

/// Como se escribe un nombre da igual: mayúsculas, espacios o guiones.
fn llano(s: &str) -> String {
    s.trim().to_lowercase().replace([' ', '_'], "-")
}

/// Lo que se pide, sin el exe delante. `None`: no hay ningún nombre, no es de aquí.
pub fn leer(args: &[String]) -> Option<Result<Comando, String>> {
    let (opciones, nombre): (Vec<&String>, Vec<&String>) = args.iter().partition(|a| a.starts_with("--"));
    if nombre.is_empty() {
        return None;
    }
    let nombre = nombre.into_iter().map(String::as_str).collect::<Vec<_>>().join(" ");
    let mut c = Comando { nombre, que: Que::Abrir, temporal: None, fijo: false };
    for o in opciones {
        match o.split_once('=').map_or((o.as_str(), None), |(a, b)| (a, Some(b))) {
            ("--cerrar", None) => c.que = Que::Cerrar,
            ("--alternar", None) => c.que = Que::Alternar,
            ("--fijo", None) => c.fijo = true,
            ("--temporal", None) => c.temporal = Some(None),
            ("--temporal", Some(m)) => match m.parse::<u32>() {
                Ok(m) if m > 0 && u64::from(m) <= reposo::MAX_MIN => c.temporal = Some(Some(m)),
                _ => return Some(Err(format!("--temporal lleva de 1 a {} minutos, y pone «{m}».", reposo::MAX_MIN))),
            },
            _ => return Some(Err(format!("No existe la opción {o}."))),
        }
    }
    if c.fijo && c.temporal.is_some() {
        return Some(Err("--fijo y --temporal no van juntas.".into()));
    }
    Some(Ok(c))
}

/// Lo hace aparte y, si no puede ser, lo notifica.
pub fn lanzar(h: &AppHandle, c: Result<Comando, String>) {
    let h = h.clone();
    std::thread::spawn(move || {
        let nombre = c.as_ref().map_or("K-Lab".to_string(), |c| c.nombre.clone());
        match c.and_then(|c| hacer(&h, &c)) {
            Ok(None) => {}
            Ok(Some(nota)) => notificar::decir(&h, &nombre, &nota),
            Err(e) => notificar::decir(&h, &format!("{nombre}: no ha podido ser"), &e),
        }
    });
}

/// Devuelve lo que el usuario tiene que saber, si hay algo.
pub fn hacer(h: &AppHandle, c: &Comando) -> Result<Option<String>, String> {
    let app = h.state::<App>();
    let n = llano(&c.nombre);
    if let Some(p) = app.manifiestos().into_iter().find(|p| p.id == n || llano(&p.nombre) == n) {
        return programa(h, &p, c);
    }
    let modelos = llm::nombres(&app);
    let id = modelos.iter().find(|(id, alias)| llano(id) == n || alias.iter().any(|a| llano(a) == n)).map(|m| m.0.clone());
    modelo(h, &id.ok_or_else(|| format!("No hay ningún programa ni modelo que se llame «{}».", c.nombre))?, c)
}

fn programa(h: &AppHandle, p: &Programa, c: &Comando) -> Result<Option<String>, String> {
    let app = h.state::<App>();
    let abierto = app.estado_de(p).encendido;
    if c.que == Que::Cerrar || (c.que == Que::Alternar && abierto) {
        return if abierto { ordenes::cerrar(&app, p).map(|()| None) } else { Ok(None) };
    }
    // Lo que abre el usuario se queda, también si ya lo había abierto K-Lab por una petición.
    reposo::olvidar(&app, &p.id);
    if !abierto {
        ordenes::ejecutar(h, "accion", &json!({ "id": p.id, "que": "arrancar" }))?;
    }
    match c.temporal {
        None => Ok(None),
        Some(_) if !reposo::puede(p) => Ok(Some("Se queda abierto: K-Lab no puede saber cuándo se deja de usar, así que no lo cerrará solo.".into())),
        Some(min) => {
            reposo::cuando_abra(h, p, min);
            Ok(None)
        }
    }
}

fn modelo(h: &AppHandle, id: &str, c: &Comando) -> Result<Option<String>, String> {
    let app = h.state::<App>();
    let (_, g) = llm::motor(&app).ok_or("No hay ningún motor de modelos.")?;
    let cargado = llm::cargados(g.motor).iter().any(|m| m == id);
    if c.que == Que::Cerrar || (c.que == Que::Alternar && cargado) {
        reposo::fijar(&app, id, false);
        return if cargado { llm::descargar(&app, id).map(|()| None) } else { Ok(None) };
    }
    // Recién abierto, K-Lab puede tardar un momento en tener su puerto.
    for _ in 0..60 {
        if app.llm.escuchando() {
            break;
        }
        std::thread::sleep(Duration::from_millis(250));
    }
    if !cargado {
        // Por la puerta de todos: abre Llama-Swap si hace falta y pide el turno de la gráfica.
        let pide = json!({ "model": id, "messages": [{ "role": "user", "content": "." }], "max_tokens": 1 });
        gpu::enviar_a_en(&format!("http://127.0.0.1:{}/v1/chat/completions", g.puerto), Some(pide), 600).map_err(|e| format!("No se ha podido cargar: {e:#}"))?;
    }
    reposo::fijar(&app, id, c.fijo);
    Ok(c.temporal.is_some().then(|| "Cargado. Cuánto tarda en descargarse sin uso se cambia en la ficha de Llama-Swap.".into()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn de(s: &str) -> Option<Result<Comando, String>> {
        leer(&s.split_whitespace().map(String::from).collect::<Vec<_>>())
    }

    #[test]
    fn lee_lo_que_se_pide() {
        let c = |nombre: &str, que, temporal, fijo| Some(Ok(Comando { nombre: nombre.into(), que, temporal, fijo }));
        assert_eq!(de("radio-slop"), c("radio-slop", Que::Abrir, None, false));
        assert_eq!(de("Radio Slop --alternar"), c("Radio Slop", Que::Alternar, None, false));
        assert_eq!(de("--cerrar libra"), c("libra", Que::Cerrar, None, false));
        assert_eq!(de("libra --temporal"), c("libra", Que::Abrir, Some(None), false));
        assert_eq!(de("libra --temporal=60"), c("libra", Que::Abrir, Some(Some(60)), false));
        assert_eq!(de("traductor --fijo"), c("traductor", Que::Abrir, None, true));
        // Lo que no lleva nombre es de otros: --oculto, --pausa, --liberar.
        assert_eq!(de("--oculto"), None);
        assert_eq!(de(""), None);
        for malo in ["libra --temporal=0", "libra --temporal=x", "libra --temporal --fijo", "libra --cerar", "libra --cerrar=1"] {
            assert!(de(malo).unwrap().is_err(), "{malo}");
        }
        assert_eq!(llano("Radio Slop"), "radio-slop");
    }
}
