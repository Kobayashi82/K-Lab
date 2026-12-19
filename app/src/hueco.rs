//! Hacer sitio en la gráfica entre los programas que no piden turno (la decisión, en `klab_core::hueco`). Todos cargan sus
//! modelos al usarlos, no al abrirse: se hace cuando uno empieza a cargar y lo que suele ocupar no cabe, o cuando la está
//! usando y casi no queda VRAM.
//!
//! Echo, Radio Slop y Anyone no entran: lo suyo lo llevan los turnos. Tampoco se toca lo que usa un turno. Se libera
//! sin cerrar el programa si se puede (`suelta` en su manifiesto) y, si no, cerrándolo.
//!
//! Además, un programa puede tener puesto que suelte la gráfica tras un rato sin usarse.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::Path;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant};

use klab_core::hueco::{Nivel, Ocupa, decidir};
use klab_core::turnos::{self, Tamanos};
use klab_core::{Programa, grafica};
use serde::Serialize;
use serde_json::json;
use tauri::{AppHandle, Manager};

use crate::{App, ordenes, reparto};

/// Con menos que esto libre, la gráfica está llena.
const LLENA_MB: u64 = 1500;
/// Lo que ocupa menos no merece la pena quitarlo.
const ESTORBA_MB: u64 = 1000;
/// Con menos que esto sin tocarla, se da por hecho que está en algo.
const USANDO_S: f64 = 15.0;
/// Cuánto se calla una pregunta que se contestó con «Dejarlo».
const CALLAR: Duration = Duration::from_secs(30 * 60);
/// Lo que dura una pregunta sin contestar.
const PREGUNTA: Duration = Duration::from_secs(120);

#[derive(Clone, Serialize)]
pub struct Pregunta {
    id: u64,
    /// Quién necesita el sitio.
    quien: String,
    nombre: String,
    necesita: u64,
    libre: u64,
    programas: Vec<Estorba>,
    #[serde(skip)]
    desde: Option<Instant>,
}

#[derive(Clone, Serialize)]
struct Estorba {
    id: String,
    nombre: String,
    vram: u64,
    /// Se está usando ahora mismo.
    usando: bool,
    /// Para liberarlo hay que cerrarlo.
    cierra: bool,
}

/// Lo último que se sabe de un programa en la gráfica.
struct Uso {
    vram: u64,
    ultimo: Instant,
}

pub struct Huecos {
    usos: Mutex<HashMap<String, Uso>>,
    picos: Mutex<Tamanos>,
    preguntas: Mutex<Vec<Pregunta>>,
    callados: Mutex<HashMap<(String, String), Instant>>,
    /// Ya se está liberando algo.
    ocupado: AtomicBool,
    siguiente: AtomicU64,
}

impl Huecos {
    pub fn new(datos: &Path) -> Self {
        Huecos {
            usos: Default::default(),
            picos: Mutex::new(Tamanos::abrir(&datos.join("grafica").join("programas.json"))),
            preguntas: Default::default(),
            callados: Default::default(),
            ocupado: AtomicBool::new(false),
            siguiente: AtomicU64::new(1),
        }
    }

    pub fn preguntas(&self) -> Vec<Pregunta> {
        self.preguntas.lock().unwrap().clone()
    }

    /// Cuánto hace que un programa no toca la gráfica, si tiene algo en ella.
    pub fn quieto(&self, id: &str) -> Option<Duration> {
        self.usos.lock().unwrap().get(id).map(|u| u.ultimo.elapsed())
    }

    /// Los que ocupan un buen trozo de la gráfica, y si la están usando.
    pub fn ocupan(&self) -> Vec<(String, bool)> {
        self.usos.lock().unwrap().iter().filter(|(_, u)| u.vram >= ESTORBA_MB).map(|(id, u)| (id.clone(), u.ultimo.elapsed().as_secs_f64() < USANDO_S)).collect()
    }

    /// Lo más que ha ocupado en sus últimas cargas.
    pub fn pico(&self, id: &str) -> Option<u32> {
        self.picos.lock().unwrap().mib(id)
    }
}

fn cliente(p: &Programa) -> bool {
    reparto::CLIENTES.contains(&p.id.as_str())
}

/// Si tiene sentido darle prioridad: usa la gráfica y no va por turnos.
pub fn elegible(app: &App, p: &Programa) -> bool {
    !cliente(p) && p.pasarela.is_none() && (!p.gpu.is_empty() || p.suelta.is_some() || app.huecos.pico(&p.id).is_some())
}

fn lo_usa_un_turno(p: &Programa, turnos: &BTreeSet<String>) -> bool {
    p.gpu.iter().chain(&p.suelta).any(|r| turnos.contains(r))
}

/// Los recursos que usa o espera algún turno.
pub fn en_turno(app: &App) -> BTreeSet<String> {
    app.reparto.con_leer(|a| a.turnos.values().filter(|t| !t.estado.acabado()).flat_map(|t| t.necesita.iter().cloned()).collect())
}

/// Tras cada medida (cada 2 s): quién usa la gráfica, quién lleva un rato sin usarla y si hace falta sitio.
pub fn mirar(app: &AppHandle) {
    let st = app.state::<App>();
    let Some(g) = grafica::sensores() else { return };
    let ahora: Vec<(String, u64, f32, usize)> = st.con_sondeo(|_, p, e| p.iter().zip(e).map(|(p, e)| (p.id.clone(), e.vram_mb, e.gpu, e.procesos.len())).collect());
    st.huecos.picos.lock().unwrap().observar(&ahora.iter().map(|(id, v, ..)| (id.clone(), *v as u32)).collect::<BTreeMap<_, _>>());
    // Los que la usan, y si están cargando.
    let mut activos: Vec<(&str, bool)> = Vec::new();
    {
        let mut usos = st.huecos.usos.lock().unwrap();
        for (id, vram, gpu, _) in &ahora {
            if *vram == 0 {
                usos.remove(id);
                continue;
            }
            // Recién visto cuenta como usado: se está cargando.
            let u = usos.entry(id.clone()).or_insert(Uso { vram: 0, ultimo: Instant::now() });
            let carga = *vram > u.vram + 256;
            if *gpu >= 5.0 || carga {
                u.ultimo = Instant::now();
            }
            if *gpu >= 10.0 || carga {
                activos.push((id, carga));
            }
            u.vram = *vram;
        }
    }
    let libre = g.total.saturating_sub(g.usada);
    // Las preguntas que ya no vienen a cuento.
    let viejas: Vec<u64> = st
        .huecos
        .preguntas
        .lock()
        .unwrap()
        .iter()
        .filter(|q| {
            let vivo = ahora.iter().any(|a| a.0 == q.quien && a.3 > 0);
            let cabe = libre >= q.necesita.max(LLENA_MB);
            let ocupan = q.programas.iter().any(|x| ahora.iter().any(|a| a.0 == x.id && a.1 >= ESTORBA_MB));
            let d = q.desde.map_or(Duration::MAX, |d| d.elapsed());
            d > PREGUNTA || cabe || !ocupan || !vivo
        })
        .map(|q| q.id)
        .collect();
    for id in viejas {
        quitar(app, id);
    }
    if st.huecos.ocupado.load(Ordering::Relaxed) || st.reparto.con_leer(|a| a.bloqueo.motivo().is_some()) {
        return;
    }

    let pref = st.datos.preferencias();
    let turnos = en_turno(&st);
    for p in st.manifiestos().iter().filter(|p| p.voz.is_none() && elegible(&st, p) && !lo_usa_un_turno(p, &turnos)) {
        let min = pref.programas.get(&p.id).and_then(|c| c.liberar_min).unwrap_or(0);
        let sobra = min > 0 && st.huecos.usos.lock().unwrap().get(&p.id).is_some_and(|u| u.vram >= ESTORBA_MB && u.ultimo.elapsed() >= Duration::from_secs(u64::from(min) * 60));
        if sobra {
            let (app, p) = (app.clone(), p.clone());
            return aparte(&app.clone(), move || soltar(&app, &p, &format!("{min} min sin uso")));
        }
    }
    // Lo que le falta a uno para lo que suele ocupar: lo medido del programa o, la primera vez, lo de su recurso.
    let falta = |p: &Programa| {
        let medido = st.huecos.pico(&p.id).into_iter();
        let recurso = p.gpu.first().filter(|_| p.gpu.len() == 1).map(|r| st.reparto.con_leer(|a| a.mib(r)));
        let tiene = ahora.iter().find(|a| a.0 == p.id).map_or(0, |a| a.1);
        u64::from(medido.chain(recurso).max().unwrap_or(0)).saturating_sub(tiene).max(LLENA_MB)
    };
    let Some((p, necesita)) = activos
        .iter()
        .filter_map(|(id, carga)| Some((st.programa(id)?, *carga)))
        .filter(|(p, _)| elegible(&st, p))
        .map(|(p, carga)| (falta(&p), p, carga))
        .find(|(n, _, carga)| libre < LLENA_MB || (*carga && libre < *n))
        .map(|(n, p, _)| (p, n))
    else {
        return;
    };
    let app = app.clone();
    aparte(&app.clone(), move || pedir_sitio(&app, &p, necesita, libre));
}

fn aparte(app: &AppHandle, f: impl FnOnce() + Send + 'static) {
    let app = app.clone();
    app.state::<App>().huecos.ocupado.store(true, Ordering::Relaxed);
    std::thread::spawn(move || {
        f();
        app.state::<App>().huecos.ocupado.store(false, Ordering::Relaxed);
    });
}

fn pedir_sitio(app: &AppHandle, p: &Programa, necesita: u64, libre: u64) {
    let st = app.state::<App>();
    let (pref, turnos, lista) = (st.datos.preferencias(), en_turno(&st), st.manifiestos());
    let nivel = |id: &str| pref.programas.get(id).and_then(|c| c.prioridad).unwrap_or_default();
    let otros: Vec<Ocupa> = {
        let (usos, callados) = (st.huecos.usos.lock().unwrap(), st.huecos.callados.lock().unwrap());
        lista
            .iter()
            .filter(|o| o.id != p.id && !cliente(o) && !lo_usa_un_turno(o, &turnos))
            .filter(|o| o.suelta.is_some() || o.cerrar.is_some() || !o.arrancar.is_empty())
            .filter(|o| callados.get(&(p.id.clone(), o.id.clone())).is_none_or(|c| c.elapsed() > CALLAR))
            .filter_map(|o| usos.get(&o.id).filter(|u| u.vram >= ESTORBA_MB).map(|u| Ocupa { id: o.id.clone(), vram: u.vram, quieto_s: u.ultimo.elapsed().as_secs_f64(), prioridad: nivel(&o.id) }))
            .collect()
    };
    let plan = decidir(necesita, libre, nivel(&p.id), otros.clone());
    let de = |id: &String| lista.iter().find(|o| o.id == *id);
    for o in plan.solos.iter().filter_map(de) {
        soltar(app, o, &format!("hace sitio a {}", p.nombre));
    }
    if plan.preguntar.is_empty() {
        return;
    }
    let programas = plan
        .preguntar
        .iter()
        .filter_map(|id| Some((de(id)?, otros.iter().find(|o| o.id == *id)?)))
        .map(|(o, u)| Estorba { id: o.id.clone(), nombre: o.nombre.clone(), vram: u.vram, usando: u.quieto_s < USANDO_S, cierra: o.suelta.is_none() })
        .collect();
    let id = {
        let mut l = st.huecos.preguntas.lock().unwrap();
        if l.iter().any(|q| q.quien == p.id) {
            return;
        }
        let id = st.huecos.siguiente.fetch_add(1, Ordering::Relaxed);
        l.push(Pregunta { id, quien: p.id.clone(), nombre: p.nombre.clone(), necesita, libre, programas, desde: Some(Instant::now()) });
        id
    };
    crate::ventana::pequena(app, format!("hueco-{id}"), format!("hueco={id}"), 400.0, 190.0);
}

/// Libera la gráfica de un programa: sin cerrarlo si se puede, o cerrándolo. Espera a que se note.
fn soltar(app: &AppHandle, p: &Programa, motivo: &str) {
    let st = app.state::<App>();
    let evento = match &p.suelta {
        // Nada: lo ha cogido un turno mientras tanto, o ya no está.
        Some(r) if tauri::async_runtime::block_on(st.reparto.liberar(&st, Some(std::slice::from_ref(r)))).is_empty() => return,
        Some(_) => "libera",
        None => match ordenes::cerrar(&st, p) {
            Ok(()) => "cierra",
            Err(e) => return eprintln!("no se ha podido cerrar {}: {e}", p.nombre),
        },
    };
    st.reparto.con(|a| a.historial.apuntar(json!({ "t": turnos::ahora_unix(), "evento": evento, "cliente": p.nombre, "motivo": motivo })));
    for _ in 0..20 {
        std::thread::sleep(Duration::from_secs(1));
        if st.estado_de(p).vram_mb < ESTORBA_MB {
            return;
        }
    }
}

fn quitar(app: &AppHandle, id: u64) -> Option<Pregunta> {
    let st = app.state::<App>();
    let q = {
        let mut l = st.huecos.preguntas.lock().unwrap();
        let i = l.iter().position(|q| q.id == id)?;
        l.remove(i)
    };
    if let Some(v) = app.get_webview_window(&format!("hueco-{id}")) {
        let _ = v.close();
    }
    Some(q)
}

pub fn contestar(app: &AppHandle, id: u64, si: bool) -> Result<(), String> {
    let st = app.state::<App>();
    let q = quitar(app, id).ok_or("esa pregunta ya no está")?;
    if !si {
        let mut c = st.huecos.callados.lock().unwrap();
        c.extend(q.programas.iter().map(|x| ((q.quien.clone(), x.id.clone()), Instant::now())));
        return Ok(());
    }
    let (a, lista) = (app.clone(), q.programas.iter().filter_map(|x| st.programa(&x.id)).collect::<Vec<_>>());
    aparte(app, move || {
        for p in lista {
            soltar(&a, &p, &format!("hace sitio a {}", q.nombre));
        }
    });
    Ok(())
}

/// La prioridad que llega de la interfaz.
pub fn nivel(v: &serde_json::Value) -> Result<Option<Nivel>, String> {
    serde_json::from_value(v.clone()).map_err(|_| "prioridad desconocida".into())
}
