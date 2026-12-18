//! Lo medido en la última hora, para las gráficas de Rendimiento: cada pocos segundos, la VRAM y la RAM de cada
//! programa y el total, y la CPU y la gráfica. Se mide aunque nadie esté mirando (un hilo pide la foto si hace rato
//! que nadie la ha pedido), así que al abrir la página ya hay historia. Solo en memoria: al cerrar K-Lab se pierde.

use std::{
    collections::{BTreeMap, VecDeque},
    sync::Mutex,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use serde::Serialize;

/// Cuánto se guarda y cada cuánto, como mínimo, un punto.
const DURA_S: f64 = 3600.0;
const CADA_S: f64 = 3.0;

#[derive(Clone, Serialize)]
pub struct Punto {
    /// Segundos Unix.
    pub t: f64,
    /// VRAM usada en total y RAM usada en total, en MB.
    pub vram: u64,
    pub ram: u64,
    /// CPU en %, y de la gráfica: uso en %, temperatura en °C y consumo en W.
    pub cpu: f32,
    pub uso: f32,
    pub temp: f32,
    pub w: f32,
    /// Cada programa en marcha con algo: `[VRAM, RAM]` en MB.
    pub p: BTreeMap<String, [u64; 2]>,
}

#[derive(Default)]
pub struct Historia(Mutex<VecDeque<Punto>>);

fn ahora() -> f64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64())
}

impl Historia {
    /// Apunta lo de esta foto, si el último punto es de hace un rato.
    pub fn apuntar(&self, f: &crate::Foto) {
        let t = ahora();
        let mut v = self.0.lock().unwrap();
        if v.back().is_some_and(|u| t - u.t < CADA_S - 0.5) {
            return;
        }
        let g = f.gpu.as_ref().and_then(|g| g.get("medidor")).and_then(|m| m.get("gpu"));
        let num = |k: &str| g.and_then(|g| g.get(k)).and_then(|x| x.as_f64()).unwrap_or(0.0);
        let p = f
            .programas
            .iter()
            .filter(|x| x.ahora.vram_mb > 0 || x.ahora.memoria_mb > 0)
            .map(|x| (x.programa.id.clone(), [x.ahora.vram_mb, x.ahora.memoria_mb]))
            .collect();
        v.push_back(Punto {
            t,
            vram: num("usada") as u64,
            ram: f.sistema.ram_usada_mb,
            cpu: f.sistema.cpu,
            uso: num("uso") as f32,
            temp: num("temp") as f32,
            w: num("w") as f32,
            p,
        });
        while v.front().is_some_and(|u| t - u.t > DURA_S) {
            v.pop_front();
        }
    }

    /// Los puntos posteriores a `t` (todos con 0).
    pub fn desde(&self, t: f64) -> Vec<Punto> {
        self.0.lock().unwrap().iter().filter(|p| p.t > t).cloned().collect()
    }

    fn reciente(&self) -> bool {
        self.0.lock().unwrap().back().is_some_and(|u| ahora() - u.t < CADA_S)
    }
}

/// Mide aunque nadie mire: si nadie ha pedido la foto en un rato, la pide él.
pub fn vigilar(app: tauri::AppHandle) {
    use tauri::Manager;
    std::thread::spawn(move || {
        loop {
            std::thread::sleep(Duration::from_secs_f64(CADA_S));
            let st = app.state::<crate::App>();
            if !st.historia.reciente() {
                st.foto();
            }
        }
    });
}
