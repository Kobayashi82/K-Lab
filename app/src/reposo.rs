//! Lo que K-Lab abre porque un programa lo ha pedido (Llama-Swap, los motores de voz, ComfyUI para una prueba) se cierra solo
//! tras un rato sin usarse. Lo que ha abierto el usuario, por donde sea, no se toca: se sabe por sus procesos, que se apuntan
//! al abrirlo (`datos\abiertos.json`, para acordarse aunque K-Lab se reinicie).
//!
//! Antes de cerrarse, cada motor suelta su modelo: los de la gráfica, en reparto.rs; los de lenguaje, además, Llama-Swap con su
//! `ttl`; los de voz que van en la CPU, aquí. Un modelo de lenguaje puede quedarse fijo (`K-Lab <modelo> --fijo`).
//! Los dos ratos tienen un valor general y, si se quiere, uno de cada programa.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use klab_core::{Programa, estado::puertos_en_escucha, red, turnos};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tauri::{AppHandle, Manager};

use crate::{App, acciones, gpu, hueco, ordenes};

/// Lo que se espera para cerrar si no se dice otra cosa.
pub const CERRAR_MIN: u32 = 30;
pub const MAX_MIN: u64 = 1440;
const MIRAR: Duration = Duration::from_secs(20);

/// Un proceso y cuándo arrancó: Windows reutiliza los números.
type Proceso = (u32, u64);

/// Un programa que ha abierto K-Lab, y a los cuántos minutos se cierra si al abrirlo se dijo (`--temporal=60`).
#[derive(Clone, Default, Serialize, Deserialize)]
struct Abierto {
    procesos: Vec<Proceso>,
    #[serde(default)]
    min: Option<u32>,
}

/// Lo que se recuerda aunque K-Lab se reinicie.
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Apuntado {
    programas: BTreeMap<String, Abierto>,
    /// Los modelos de lenguaje que no se descargan por no usarse, mientras sigan cargados.
    fijos: BTreeSet<String>,
}

#[derive(Default)]
pub struct Reposo {
    abiertos: Mutex<Apuntado>,
    archivo: PathBuf,
    usos: Mutex<HashMap<String, Instant>>,
    /// Se está cerrando: una petición que llegue ahora espera a que acabe y lo vuelve a abrir.
    cerrando: Mutex<Option<String>>,
    /// Se ha cerrado para actualizarlo, y era de los de K-Lab: al volver a abrirse lo sigue siendo.
    reabrir: Mutex<BTreeSet<String>>,
}

/// Lo que enseña la ficha. Sin un valor propio, vale el general.
#[derive(Serialize)]
pub struct Ficha {
    /// Lo abrió K-Lab: se cerrará solo.
    de_klab: bool,
    /// Los minutos que se dijeron al abrirlo, si se dijeron: valen hasta que se cierre.
    esta_vez: Option<u32>,
    cerrar_min: Option<u32>,
    descargar_min: Option<u32>,
}

impl Reposo {
    pub fn new(datos: &Path) -> Self {
        let archivo = datos.join("abiertos.json");
        let abiertos = std::fs::read(&archivo).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        Reposo { abiertos: Mutex::new(abiertos), archivo, ..Default::default() }
    }

    pub fn tocar(&self, id: &str) {
        self.usos.lock().unwrap().insert(id.into(), Instant::now());
    }

    fn quieto(&self, id: &str) -> Duration {
        // Sin saberlo (K-Lab acaba de abrirse), se cuenta desde ahora.
        self.usos.lock().unwrap().entry(id.into()).or_insert_with(Instant::now).elapsed()
    }

    pub fn cerrando(&self, id: &str) -> bool {
        self.cerrando.lock().unwrap().as_deref() == Some(id)
    }

    fn guardar(&self, cambio: impl FnOnce(&mut Apuntado)) {
        let mut a = self.abiertos.lock().unwrap();
        cambio(&mut a);
        if let Err(e) = crate::act_modelos::escribir(&self.archivo, &*a) {
            eprintln!("no se ha podido apuntar lo que abre K-Lab: {e:#}");
        }
    }

    pub fn fijo(&self, modelo: &str) -> bool {
        self.abiertos.lock().unwrap().fijos.contains(modelo)
    }

    /// Por sus procesos, sin mirar cuándo arrancaron: solo para enseñarlo.
    pub fn ficha(&self, p: &Programa, pids: impl Iterator<Item = u32>, c: Option<&crate::datos::Cambios>) -> Option<Ficha> {
        puede(p).then(|| {
            let a = self.abiertos.lock().unwrap();
            let suyos = a.programas.get(&p.id);
            let de_klab = pids.into_iter().any(|x| suyos.is_some_and(|l| l.procesos.iter().any(|y| y.0 == x)));
            Ficha { de_klab, esta_vez: suyos.filter(|_| de_klab).and_then(|l| l.min), cerrar_min: c.and_then(|c| c.cerrar_min), descargar_min: c.and_then(|c| c.liberar_min) }
        })
    }
}

/// Los que K-Lab abre por una petición.
pub fn puede(p: &Programa) -> bool {
    p.voz.is_some() || p.pasarela.is_some() || es_comfyui(p)
}

fn es_comfyui(p: &Programa) -> bool {
    p.gpu.iter().any(|g| g == "comfyui")
}

/// Un minuto de los ajustes. Una copia de pruebas puede tenerlos más cortos.
fn minuto() -> Duration {
    let s = std::env::var("KLAB_MINUTO_S").ok().filter(|_| crate::copia_de_pruebas()).and_then(|s| s.parse().ok());
    Duration::from_secs_f64(s.unwrap_or(60.0))
}

/// K-Lab lo acaba de abrir por una petición, y ya responde.
pub fn apuntar(app: &App, p: &Programa) {
    apuntar_con(app, p, None);
}

fn apuntar_con(app: &App, p: &Programa, min: Option<u32>) {
    let procesos: Vec<Proceso> = app.estado_de(p).procesos.iter().filter_map(|x| Some((x.pid, app.inicio_de(x.pid)?))).collect();
    app.reposo.tocar(&p.id);
    app.reposo.guardar(|a| {
        a.programas.insert(p.id.clone(), Abierto { procesos, min });
    });
}

/// Deja de ser de los que se cierran solos.
pub fn olvidar(app: &App, id: &str) {
    if app.reposo.abiertos.lock().unwrap().programas.contains_key(id) {
        app.reposo.guardar(|a| {
            a.programas.remove(id);
        });
    }
}

/// Deja fijo un modelo cargado, o lo suelta.
pub fn fijar(app: &App, modelo: &str, si: bool) {
    if app.reposo.fijo(modelo) != si {
        app.reposo.guardar(|a| {
            if si { a.fijos.insert(modelo.into()) } else { a.fijos.remove(modelo) };
        });
    }
}

fn de_klab(app: &App, id: &str) -> bool {
    let l = app.reposo.abiertos.lock().unwrap().programas.get(id).cloned().unwrap_or_default();
    l.procesos.iter().any(|(pid, inicio)| app.inicio_de(*pid) == Some(*inicio))
}

/// Antes de cerrarlo para actualizarlo.
pub fn se_va_a_reabrir(app: &App, id: &str) {
    if de_klab(app, id) {
        app.reposo.reabrir.lock().unwrap().insert(id.into());
    }
}

/// Se ha vuelto a abrir tras actualizarlo: si era de los de K-Lab, lo sigue siendo en cuanto tenga procesos.
pub fn reabierto(h: &AppHandle, p: &Programa) {
    if !h.state::<App>().reposo.reabrir.lock().unwrap().remove(&p.id) {
        return;
    }
    cuando_abra(h, p, None);
}

/// Se apunta como de K-Lab en cuanto responda (o ya, si está abierto).
pub fn cuando_abra(h: &AppHandle, p: &Programa, min: Option<u32>) {
    let (h, p) = (h.clone(), p.clone());
    std::thread::spawn(move || {
        let app = h.state::<App>();
        // ComfyUI tarda: hasta tres minutos.
        for _ in 0..360 {
            if p.estado.puertos.iter().any(|x| puertos_en_escucha().contains(x)) {
                return apuntar_con(&app, &p, min);
            }
            std::thread::sleep(Duration::from_millis(500));
        }
    });
}

/// Los minutos de un programa: los suyos o los generales. Con 0, nunca.
fn espera(propio: Option<u32>, general: u32) -> Option<Duration> {
    let m = propio.unwrap_or(general);
    (m > 0).then(|| minuto() * m)
}

/// Tiene una petición a medias, o hay una prueba del Sandbox en marcha, que los usa sin pasar por la pasarela.
fn atiende(app: &App, p: &Programa) -> bool {
    let peticion = match (&p.pasarela, &p.voz) {
        (Some(_), _) => app.llm.atiende(None),
        (_, Some(_)) => app.llm.atiende(Some(&p.id)),
        _ => false,
    };
    peticion || app.sandbox.como_va().is_some_and(|v| v.fin.is_none())
}

/// Alguien lo está usando ahora mismo.
fn en_uso(app: &App, p: &Programa) -> bool {
    atiende(app, p)
        || app.trabajos.todos().iter().any(|(_, t)| t.fin.is_none())
        || p.gpu.iter().any(|r| hueco::en_turno(app).contains(r))
        // Con un modelo dentro no se cierra: antes lo tiene que soltar, y si está puesto que no lo suelte, es que se quiere ahí.
        || p.pasarela.as_ref().is_some_and(|g| gpu::leer_de(&format!("http://127.0.0.1:{}/running", g.motor)).is_none_or(|v| v["running"].as_array().is_none_or(|l| !l.is_empty())))
        || (es_comfyui(p) && (app.huecos.quieto(&p.id).is_some_and(|q| q < Duration::from_secs(60)) || con_pagina_abierta(p)))
}

/// La página de ComfyUI deja una conexión abierta. Las de K-Lab, que pregunta cada poco, no duran.
fn con_pagina_abierta(p: &Programa) -> bool {
    let Some(puerto) = p.estado.puertos.first() else { return false };
    let antes = red::conexiones_a(*puerto);
    if antes.is_empty() {
        return false;
    }
    std::thread::sleep(Duration::from_millis(1500));
    red::conexiones_a(*puerto).iter().any(|c| antes.contains(c))
}

pub fn vigilar(h: AppHandle) {
    std::thread::spawn(move || {
        loop {
            std::thread::sleep(MIRAR.min(minuto() / 3));
            let app = h.state::<App>();
            mantener_fijos(&app);
            for p in app.manifiestos().iter().filter(|p| puede(p)) {
                mirar(&app, p);
            }
        }
    });
}

/// Llama-Swap descarga un modelo cuando lleva su `ttl` sin peticiones: a los fijos se les pregunta cómo están antes de que
/// pase. El que ya no está cargado (lo ha descargado el usuario, o ha hecho falta su sitio) deja de ser fijo.
fn mantener_fijos(app: &App) {
    let fijos = app.reposo.abiertos.lock().unwrap().fijos.clone();
    let Some((_, g)) = (!fijos.is_empty()).then(|| crate::llm::motor(app)).flatten() else { return };
    let cargados = crate::llm::cargados(g.motor);
    for m in fijos {
        if cargados.contains(&m) {
            let _ = gpu::leer_de(&format!("http://127.0.0.1:{}/upstream/{m}/health", g.motor));
        } else {
            fijar(app, &m, false);
        }
    }
}

fn mirar(app: &App, p: &Programa) {
    let abiertos = puertos_en_escucha();
    let puerto = p.pasarela.as_ref().map(|g| g.motor).or(p.voz.as_ref().map(|v| v.motor)).or(p.estado.puertos.first().copied());
    let Some(puerto) = puerto.filter(|x| abiertos.contains(x)) else { return };
    // Lo que está a medias cuenta como uso hasta que acaba, no solo cuando llegó.
    if atiende(app, p) {
        app.reposo.tocar(&p.id);
    }
    let quieto = app.reposo.quieto(&p.id);
    let pref = app.datos.preferencias();
    let suyo = pref.programas.get(&p.id);

    // Los de voz de la CPU: lo abriera quien lo abriera, su modelo sobra en la RAM.
    if p.voz.as_ref().is_some_and(|v| v.recurso.is_none())
        && espera(suyo.and_then(|c| c.liberar_min), app.reparto.sin_uso_min()).is_some_and(|e| quieto >= e)
        && gpu::leer_de(&format!("http://127.0.0.1:{puerto}/estado")).is_some_and(|v| v["cargado"] == true)
        && !en_uso(app, p)
        && let Err(e) = gpu::enviar_a(&format!("http://127.0.0.1:{puerto}/descargar"), None)
    {
        eprintln!("{} no ha soltado su modelo: {e:#}", p.nombre);
    }

    let esta_vez = app.reposo.abiertos.lock().unwrap().programas.get(&p.id).and_then(|a| a.min);
    let Some(e) = espera(esta_vez.or(suyo.and_then(|c| c.cerrar_min)), pref.cerrar_min.unwrap_or(CERRAR_MIN)) else { return };
    if quieto < e || !de_klab(app, &p.id) {
        return;
    }
    if en_uso(app, p) {
        return app.reposo.tocar(&p.id);
    }
    // Primero se dice que se cierra y después se vuelve a mirar: una petición se apunta antes de mirar si se está cerrando.
    let _uno = app.llm.arranque.blocking_lock();
    *app.reposo.cerrando.lock().unwrap() = Some(p.id.clone());
    if app.reposo.quieto(&p.id) >= e && !en_uso(app, p) {
        cerrar(app, p, puerto, e);
    }
    *app.reposo.cerrando.lock().unwrap() = None;
}

fn cerrar(app: &App, p: &Programa, puerto: u16, e: Duration) {
    crate::notificar::se_cierra(&p.id);
    // El cierre de Llama-Swap termina también los llama-server de otros: aquí, solo lo suyo.
    let r = if p.pasarela.is_some() {
        let pids: Vec<u32> = app.estado_de(p).procesos.iter().map(|x| x.pid).collect();
        acciones::terminar(&pids).map_err(|e| format!("{e:#}"))
    } else {
        ordenes::cerrar(app, p)
    };
    if let Err(e) = r {
        return eprintln!("no se ha podido cerrar {}: {e}", p.nombre);
    }
    let min = (e.as_secs_f64() / minuto().as_secs_f64()).round();
    app.reparto.con(|a| a.historial.apuntar(json!({ "t": turnos::ahora_unix(), "evento": "cierra", "cliente": p.nombre, "motivo": format!("{min} min sin uso") })));
    for _ in 0..60 {
        if !puertos_en_escucha().contains(&puerto) {
            break;
        }
        std::thread::sleep(Duration::from_millis(250));
    }
    olvidar(app, &p.id);
}

/// Los dos valores generales, en minutos; con `cambios`, antes los cambia. El de descargar llega también a los modelos de
/// Llama-Swap que lo siguen.
pub fn generales(app: &App, cambios: Option<&Value>) -> Result<Value, String> {
    let dicho = |k: &str| match cambios.and_then(|c| c.get(k)) {
        None | Some(Value::Null) => Ok(None),
        Some(v) => v.as_u64().filter(|m| *m <= MAX_MIN).map(|m| Some(m as u32)).ok_or(format!("{k}: de 0 a {MAX_MIN} minutos")),
    };
    let (descargar, cerrar) = (dicho("descargar_min")?, dicho("cerrar_min")?);
    if let Some(m) = descargar.filter(|m| *m != app.reparto.sin_uso_min()) {
        crate::llm::cambiar_general(app, app.reparto.sin_uso_min() * 60, m * 60).map_err(|e| format!("{e:#}"))?;
        app.reparto.ajustes(Some(&json!({ "sin_uso_s": m * 60 })))?;
    }
    if let Some(m) = cerrar {
        app.datos.cambiar(|p| p.cerrar_min = Some(m)).map_err(|e| format!("{e:#}"))?;
    }
    Ok(json!({ "descargar_min": app.reparto.sin_uso_min(), "cerrar_min": app.datos.preferencias().cerrar_min.unwrap_or(CERRAR_MIN) }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn el_propio_manda_y_cero_es_nunca() {
        assert_eq!(espera(None, 30), Some(Duration::from_secs(1800)));
        assert_eq!(espera(Some(5), 30), Some(Duration::from_secs(300)));
        assert_eq!(espera(Some(0), 30), None);
        assert_eq!(espera(None, 0), None);
        assert_eq!(espera(Some(5), 0), Some(Duration::from_secs(300)));
    }
}
