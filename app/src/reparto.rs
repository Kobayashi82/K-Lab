//! El reparto de la gráfica (lo que hacía GPU Swap): da los turnos (`klab_core::turnos`), sabe qué hay cargado, descarga
//! lo que estorba, mide lo que ocupa cada cosa y vigila los juegos. Los programas le hablan por el 8095 (`api_gpu.rs`)
//! con la misma API de siempre.
//!
//! Solo actúa mientras tiene ese puerto: así nunca hay dos repartiendo a la vez.
//!
//! Qué hay cargado:
//! - Los modelos de lenguaje, lo que diga Llama-Swap (`/running`). Se descargan uno a uno.
//! - ComfyUI, si tiene modelos en la gráfica (`/system_stats`). Se sueltan con `/free`.
//! - Los motores de voz que usan la gráfica (Libra), lo que diga cada uno (`/estado`). Se sueltan con `/descargar`.
//! - Lo que vive dentro de un programa (el Libra de Echo), lo que diga él. Para descargarlo se le pide por su canal.
//!
//! Qué se descarga:
//! - Lo que usan los turnos activos no se toca.
//! - Si lo cargado y lo que piden los turnos no cabe, lo que lleva más sin usarse. Sin ningún turno no se descarga nada
//!   por falta de sitio: no estorba a nadie.
//! - Al empezar un juego o una pausa, todo lo de los programas. Lo que se cargue después es cosa del usuario.
//! - Lo que haya usado algún turno y lleve un rato sin usarse. Lo que cargue el usuario por su cuenta, no.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use klab_core::juegos::{self, Vigia};
use klab_core::turnos::{self, Ajustes, Arbitro, Clave, Estado, Tamanos, clave};
use klab_core::{estado::puertos_en_escucha, grafica, red};
use serde_json::{Value, json};
use tauri::{AppHandle, Manager};
use tokio::sync::{Notify, mpsc, watch};

use crate::App;

/// Tras pedir una descarga, no se repite antes de esto.
const ENFRIAR_S: f64 = 5.0;
const CADA: Duration = Duration::from_secs(2);

/// `KLAB_GPU_TIEMPOS`: en una copia de pruebas, plazos cortos (`ttl,ttl_espera,gracia,espera_http`) y sin medir la
/// gráfica de verdad.
fn tiempos_de_prueba() -> Option<turnos::Tiempos> {
    let t = std::env::var("KLAB_GPU_TIEMPOS").ok().filter(|_| crate::copia_de_pruebas())?;
    let v: Vec<f64> = t.split(',').filter_map(|x| x.parse().ok()).collect();
    Some(turnos::Tiempos { ttl_s: *v.first()?, ttl_espera_s: *v.get(1)?, gracia_s: *v.get(2)?, espera_http_s: *v.get(3)?, ..Default::default() })
}
/// ComfyUI con más VRAM que esto tiene modelos cargados.
const COMFY_CARGADO: f64 = 512.0 * 1_048_576.0;
/// Los programas que piden turno: lo suyo no es «de otros» aunque aún no hayan dicho quiénes son.
pub const CLIENTES: &[&str] = &["echo", "radio-slop", "anyone"];

#[derive(Clone, PartialEq)]
enum Fuente {
    /// Los modelos en marcha, y el puerto de cada uno.
    Modelos(BTreeMap<String, u16>),
    ComfyUI,
    /// Un motor de voz, y su puerto.
    Voz(u16),
    Cliente,
}

struct Cargado {
    fuente: Fuente,
    uso: f64,
    /// Lo ha usado algún turno.
    nuestro: bool,
    /// Cuándo lo usó por última vez cada programa.
    usos: HashMap<String, f64>,
}

/// Todo lo que cambia, detrás de un solo cerrojo. Nunca se espera a nada con él echado.
struct Dentro {
    arb: Arbitro,
    tam: Tamanos,
    cargados: BTreeMap<Clave, Cargado>,
    /// Los segundos sin uso tras los que se descarga cada cosa, si no son los generales. Con 0, nunca.
    ratos: BTreeMap<Clave, f64>,
    pedidas: HashMap<Clave, f64>,
    /// El proceso de cada programa (y cuándo arrancó), para saber qué VRAM es suya.
    pids: HashMap<String, (u32, u64)>,
    canales: HashMap<String, Vec<(u64, mpsc::UnboundedSender<Value>)>>,
    bloqueado: bool,
    vigia: Vigia,
    medidor: Option<Value>,
    ajenas: Vec<(i64, Vec<String>)>,
}

/// Lo que hay que descargar, para hacerlo sin el cerrojo.
struct Descarga {
    clave: Clave,
    fuente: Fuente,
}

pub struct Reparto {
    dentro: Mutex<Dentro>,
    inicio: Instant,
    /// Cuenta los cambios: quien espera un turno mira si es el suyo.
    cambio: watch::Sender<u64>,
    despertar: Notify,
    activo: AtomicBool,
    ajustes: std::path::PathBuf,
}

impl Reparto {
    pub fn new(datos: &Path) -> Self {
        let dir = datos.join("grafica");
        let _ = std::fs::create_dir_all(&dir);
        let ajustes = dir.join("ajustes.json");
        let aj: Ajustes = std::fs::read(&ajustes).ok().and_then(|b| serde_json::from_slice(&b).inspect_err(|e| eprintln!("los ajustes de la gráfica no se entienden: {e}")).ok()).unwrap_or_default();
        let inicio = Instant::now();
        let tam = Tamanos::abrir(&dir.join("medidas.json"));
        let mut arb = Arbitro::new(aj, move || inicio.elapsed().as_secs_f64());
        arb.medido = tam.todos();
        if let Some(t) = tiempos_de_prueba() {
            arb.aj.tiempos = t;
        }
        Reparto {
            dentro: Mutex::new(Dentro { arb, tam, cargados: BTreeMap::new(), ratos: BTreeMap::new(), pedidas: HashMap::new(), pids: HashMap::new(), canales: HashMap::new(), bloqueado: false, vigia: Vigia::default(), medidor: None, ajenas: Vec::new() }),
            inicio,
            cambio: watch::Sender::new(0),
            despertar: Notify::new(),
            activo: AtomicBool::new(false),
            ajustes,
        }
    }

    fn ahora(&self) -> f64 {
        self.inicio.elapsed().as_secs_f64()
    }

    pub fn activo(&self) -> bool {
        self.activo.load(Ordering::Relaxed)
    }

    pub fn poner_activo(&self, si: bool, datos: &Path) {
        if si && !self.activo() {
            self.dentro.lock().unwrap().arb.historial.abrir(&datos.join("grafica").join("historial.jsonl"));
        }
        self.activo.store(si, Ordering::Relaxed);
        if !si {
            self.dentro.lock().unwrap().medidor = None;
        }
    }

    /// Cambia algo del árbitro; luego reparte los avisos y despierta a quien espera.
    pub fn con<T>(&self, f: impl FnOnce(&mut Arbitro) -> T) -> T {
        let r = {
            let mut d = self.dentro.lock().unwrap();
            let r = f(&mut d.arb);
            for (cliente, aviso) in std::mem::take(&mut d.arb.avisos) {
                d.decir(&cliente, &aviso);
            }
            r
        };
        self.cambio.send_modify(|n| *n += 1);
        self.despertar.notify_one();
        r
    }

    /// Mira algo del árbitro sin cambiar nada.
    pub fn con_leer<T>(&self, f: impl FnOnce(&Arbitro) -> T) -> T {
        f(&self.dentro.lock().unwrap().arb)
    }

    fn estado_de(&self, id: u64) -> Option<Estado> {
        self.dentro.lock().unwrap().arb.turnos.get(&id).map(|t| t.estado)
    }

    /// Espera a que el turno cambie de estado, como mucho `s` segundos.
    pub async fn esperar(&self, id: u64, s: f64) {
        struct Escucha<'a>(&'a Reparto, u64);
        impl Drop for Escucha<'_> {
            fn drop(&mut self) {
                self.0.dentro.lock().unwrap().arb.deja_de_escuchar(self.1);
            }
        }
        let mut rx = self.cambio.subscribe();
        let antes = {
            let mut d = self.dentro.lock().unwrap();
            let Some(t) = d.arb.turnos.get_mut(&id) else { return };
            t.escuchando += 1;
            t.estado
        };
        let _e = Escucha(self, id);
        let _ = tokio::time::timeout(Duration::from_secs_f64(s.max(0.0)), async {
            while self.estado_de(id) == Some(antes) && rx.changed().await.is_ok() {}
        })
        .await;
    }

    /// El programa dice su proceso: lo que cuelgue de él cuenta para él.
    pub fn registrar_pid(&self, app: &App, cliente: &str, pid: u32) {
        if pid == 0 || cliente.is_empty() || self.dentro.lock().unwrap().pids.get(cliente).is_some_and(|p| p.0 == pid) {
            return;
        }
        if let Some(t) = app.inicio_de(pid) {
            self.dentro.lock().unwrap().pids.insert(cliente.into(), (pid, t));
        }
    }

    // ---------- El canal de cada programa ----------

    pub fn abrir_canal(&self, cliente: &str) -> (u64, mpsc::UnboundedReceiver<Value>) {
        static N: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let (tx, rx) = mpsc::unbounded_channel();
        let n = N.fetch_add(1, Ordering::Relaxed);
        self.dentro.lock().unwrap().canales.entry(cliente.into()).or_default().push((n, tx));
        (n, rx)
    }

    /// Sin canal, el programa se ha cerrado: lo suyo ya no ocupa (o no se le puede pedir que lo suelte).
    pub fn cerrar_canal(&self, cliente: &str, n: u64) {
        let mut d = self.dentro.lock().unwrap();
        let vacio = d.canales.get_mut(cliente).is_some_and(|l| {
            l.retain(|c| c.0 != n);
            l.is_empty()
        });
        if vacio {
            d.canales.remove(cliente);
            d.cargados.retain(|k, c| !(k.0 == cliente && c.fuente == Fuente::Cliente));
        }
    }

    /// Un programa dice que ha cargado o soltado algo suyo.
    pub fn cargado(&self, cliente: &str, recurso: &str, si: bool) -> Result<(), String> {
        if !turnos::existe(recurso) {
            return Err(format!("recurso desconocido: {recurso}"));
        }
        let ahora = self.ahora();
        self.dentro.lock().unwrap().poner(clave(cliente, recurso), Fuente::Cliente, si, ahora);
        self.despertar.notify_one();
        Ok(())
    }

    // ---------- Descargar ----------

    /// Descarga lo que se pida (o todo) si ningún turno lo está usando.
    pub async fn liberar(&self, app: &App, recursos: Option<&[String]>) -> Vec<String> {
        let l = {
            let d = self.dentro.lock().unwrap();
            let usadas = d.necesarias();
            d.cargados.keys().filter(|k| !usadas.contains(*k) && recursos.is_none_or(|r| r.contains(&k.1))).cloned().collect::<Vec<_>>()
        };
        self.descargar(app, l, "pedido", true).await
    }

    /// Un programa no lo va a necesitar pronto: fuera ya si nadie lo usa ni lo espera y ningún otro lo ha usado hace poco.
    pub async fn suelto(&self, app: &App, cliente: &str, recursos: Option<&[String]>) -> Vec<String> {
        let ahora = self.ahora();
        let l = {
            let mut d = self.dentro.lock().unwrap();
            let (usadas, esperadas, rato) = (d.necesarias(), d.esperadas(), d.arb.aj.sin_uso_s);
            let mut l = Vec::new();
            for (k, c) in d.cargados.iter_mut().filter(|(k, _)| recursos.is_none_or(|r| r.contains(&k.1))) {
                c.usos.remove(cliente);
                let de_otro = c.usos.values().any(|u| ahora - u < rato);
                if c.nuestro && !de_otro && !usadas.contains(k) && !esperadas.contains(k) {
                    l.push(k.clone());
                }
            }
            l
        };
        self.descargar(app, l, &format!("suelto ({cliente})"), true).await
    }

    async fn descargar(&self, app: &App, claves: Vec<Clave>, motivo: &str, forzar: bool) -> Vec<String> {
        let ahora = self.ahora();
        let l: Vec<Descarga> = {
            let mut d = self.dentro.lock().unwrap();
            claves
                .into_iter()
                .filter_map(|k| {
                    if !forzar && d.pedidas.get(&k).is_some_and(|t| ahora - t < ENFRIAR_S) {
                        return None;
                    }
                    let fuente = d.cargados.get(&k)?.fuente.clone();
                    d.pedidas.insert(k.clone(), ahora);
                    d.arb.historial.apuntar(json!({ "t": turnos::ahora_unix(), "evento": "descarga", "recurso": k.1, "cliente": (k.0 != "*").then_some(&k.0), "motivo": motivo }));
                    Some(Descarga { clave: k, fuente })
                })
                .collect()
        };
        let mut hechas = Vec::new();
        for x in l {
            let (dueno, recurso) = x.clave.clone();
            let fuera = match x.fuente {
                Fuente::Cliente => {
                    // Sin canal no se le puede pedir: se da por soltado. Con canal, lo dirá él.
                    !self.dentro.lock().unwrap().decir(&dueno, &json!({ "tipo": "suelta", "recurso": recurso, "motivo": motivo }))
                }
                Fuente::Modelos(m) => {
                    let puerto = app.motor_llm();
                    pedir(move || m.keys().all(|m| puerto.is_some_and(|p| enviar(&format!("http://127.0.0.1:{p}/api/models/unload/{m}"), None)))).await
                }
                Fuente::Voz(p) => pedir(move || enviar(&format!("http://127.0.0.1:{p}/descargar"), None)).await,
                Fuente::ComfyUI => {
                    let puerto = app.puerto_comfyui();
                    pedir(move || puerto.is_some_and(|p| enviar(&format!("http://127.0.0.1:{p}/free"), Some(json!({ "unload_models": true, "free_memory": true }))))).await
                }
            };
            if fuera {
                let mut d = self.dentro.lock().unwrap();
                d.cargados.remove(&x.clave);
                d.pedidas.remove(&x.clave);
            }
            hechas.push(format!("{dueno}/{recurso}"));
        }
        hechas
    }

    /// Por qué sigue esperando el turno de un programa, en palabras.
    pub fn por_que_espera(&self, cliente: &str) -> String {
        let v = self.dentro.lock().unwrap().arb.estado();
        let nombres = |l: &Value, k: &str| l.as_array().into_iter().flatten().filter_map(|x| if k.is_empty() { x.as_str() } else { x[k].as_str() }).map(str::to_string).collect::<BTreeSet<_>>().into_iter().collect::<Vec<_>>().join(", ");
        if let Some(b) = v["bloqueo"].as_str() {
            return if b == "juego" { "Hay un juego abierto.".into() } else { "Los turnos están en pausa.".into() };
        }
        let suyo = v["cola"].as_array().into_iter().flatten().find(|t| t["cliente"] == cliente).cloned().unwrap_or_default();
        if let Some(e) = suyo.get("espera_vram") {
            let quien = nombres(&e["programas"], "");
            return format!("No hay sitio: otros programas ocupan {:.1} GB{}.", e["mib"].as_f64().unwrap_or(0.0) / 1024.0, if quien.is_empty() { String::new() } else { format!(" ({quien})") }).replacen('.', ",", 1);
        }
        let otros = v["activos"].as_array().into_iter().flatten().filter(|t| t["cliente"] != cliente).cloned().collect();
        match nombres(&Value::Array(otros), "cliente") {
            x if x.is_empty() => String::new(),
            x => format!("La está usando {x}."),
        }
    }

    /// Si hay algo cargado que no sea de estos recursos.
    pub fn hay_mas_que(&self, recursos: &[String]) -> bool {
        self.dentro.lock().unwrap().cargados.keys().any(|k| !recursos.contains(&k.1))
    }

    /// Lo que toca descargar ahora, y por qué.
    fn que_sobra(&self) -> Vec<(Vec<Clave>, &'static str)> {
        let ahora = self.ahora();
        let mut d = self.dentro.lock().unwrap();
        let d = &mut *d;
        let activos: Vec<(String, BTreeSet<Clave>)> = d.arb.activos().iter().map(|i| (d.arb.turnos[i].cliente.clone(), d.arb.claves(&[*i]))).collect();
        for (cliente, claves) in &activos {
            for k in claves {
                if let Some(c) = d.cargados.get_mut(k) {
                    c.usos.insert(cliente.clone(), ahora);
                    (c.uso, c.nuestro) = (ahora, true);
                }
            }
        }
        let usadas = d.necesarias();
        let bloqueado = d.arb.bloqueo.motivo().is_some();
        let antes = std::mem::replace(&mut d.bloqueado, bloqueado);
        let empieza = bloqueado && !antes;
        if bloqueado {
            let fuera = |(k, c): &(&Clave, &Cargado)| empieza && !usadas.contains(*k) && (c.nuestro || c.fuente == Fuente::Cliente);
            return vec![(d.cargados.iter().filter(fuera).map(|(k, _)| k.clone()).collect(), "bloqueo")];
        }
        let (general, esperadas) = (d.arb.aj.sin_uso_s, d.esperadas());
        let rato = |k: &Clave| d.ratos.get(k).copied().unwrap_or(general);
        let sin_uso = |(k, c): &(&Clave, &Cargado)| rato(k) > 0.0 && c.nuestro && c.fuente != Fuente::Cliente && !usadas.contains(*k) && !esperadas.contains(*k) && ahora - c.uso >= rato(k);
        let viejas: Vec<Clave> = d.cargados.iter().filter(sin_uso).map(|(k, _)| k.clone()).collect();

        let mut sitio = Vec::new();
        let mut total = d.arb.suma(&usadas.iter().chain(d.cargados.keys()).cloned().collect());
        if !usadas.is_empty() {
            let mut libres: Vec<(&Clave, f64)> = d.cargados.iter().filter(|(k, _)| !usadas.contains(*k)).map(|(k, c)| (k, c.uso)).collect();
            libres.sort_by(|a, b| a.1.total_cmp(&b.1));
            for (k, _) in libres {
                if total <= i64::from(d.arb.aj.presupuesto_mib) {
                    break;
                }
                total -= i64::from(d.arb.mib(&k.1));
                sitio.push(k.clone());
            }
        }
        vec![(viejas, "sin uso"), (sitio, "hace falta sitio")]
    }

    /// Qué tienen cargado Llama-Swap y ComfyUI.
    async fn sondeo(&self, app: &App) {
        let (llm, comfy, voces) = (app.motor_llm(), app.puerto_comfyui(), app.voces());
        let Some((modelos, comfy, voces)) = tokio::task::spawn_blocking(move || {
            let abiertos = puertos_en_escucha();
            let leer = |p: Option<u16>, ruta: &str| p.filter(|p| abiertos.contains(p)).and_then(|p| crate::gpu::leer_de(&format!("http://127.0.0.1:{p}{ruta}")));
            let modelos: Vec<(String, u16)> = leer(llm, "/running")
                .and_then(|v| v["running"].as_array().cloned())
                .into_iter()
                .flatten()
                .filter(|m| m["state"] != "stopped")
                .filter_map(|m| {
                    let puerto = m["proxy"].as_str().and_then(|p| p.trim_end_matches('/').rsplit(':').next()?.parse().ok()).unwrap_or(0);
                    Some((m["model"].as_str()?.to_string(), puerto))
                })
                .collect();
            let comfy = leer(comfy, "/system_stats").is_some_and(|v| v["devices"][0]["torch_vram_total"].as_f64().unwrap_or(0.0) > COMFY_CARGADO);
            let voces: Vec<(u16, String, bool)> = voces.into_iter().map(|(p, r)| (p, r, leer(Some(p), "/estado").is_some_and(|v| v["cargado"] == true))).collect();
            (modelos, comfy, voces)
        })
        .await
        .ok() else {
            return;
        };
        // Los que van en la CPU no están en la gráfica: no cuentan.
        let modelos: Vec<_> = modelos.into_iter().filter_map(|(m, p)| Some((app.recurso_llm(&m)?, m, p))).collect();
        let ratos = ratos(app, &modelos);
        let ahora = self.ahora();
        let mut d = self.dentro.lock().unwrap();
        d.ratos = ratos;
        for recurso in ["qwen4", "bonsai", "traductor"] {
            let m: BTreeMap<String, u16> = modelos.iter().filter(|x| x.0 == recurso).map(|x| (x.1.clone(), x.2)).collect();
            let hay = !m.is_empty();
            d.poner(clave("", recurso), Fuente::Modelos(m), hay, ahora);
        }
        d.poner(clave("", "comfyui"), Fuente::ComfyUI, comfy, ahora);
        for (puerto, r, cargado) in voces {
            let k = clave("", &r);
            d.poner(k.clone(), Fuente::Voz(puerto), cargado, ahora);
            // Solo se carga a petición de un programa, aunque su turno haya sido tan corto que no se haya visto.
            if let Some(c) = d.cargados.get_mut(&k) {
                c.nuestro = true;
            }
        }
    }

    // ---------- Medir ----------

    /// Una medida: la gráfica, lo que ocupa cada recurso (para aprender su tamaño) y lo de los programas que no piden turno.
    fn medir(&self, app: &App) {
        let Some(g) = grafica::sensores() else {
            self.dentro.lock().unwrap().medidor = None;
            return;
        };
        let (puertos, pids, exclusivos) = {
            let d = self.dentro.lock().unwrap();
            let mut puertos: Vec<(u16, String)> = Vec::new();
            for (k, c) in &d.cargados {
                if let Fuente::Modelos(m) = &c.fuente {
                    puertos.extend(m.values().map(|p| (*p, k.1.clone())));
                }
            }
            puertos.extend(app.puerto_comfyui().map(|p| (p, "comfyui".to_string())));
            puertos.extend(app.voces());
            // Lo que tiene cada programa que no es de todos: si solo es una cosa, su tamaño es lo que ocupa el programa.
            let mut ex: HashMap<String, BTreeSet<String>> = HashMap::new();
            let activas = d.arb.activos().into_iter().flat_map(|i| d.arb.claves(&[i])).collect::<Vec<_>>();
            for (c, r) in activas.into_iter().chain(d.cargados.keys().cloned()).filter(|k| k.0 != "*") {
                ex.entry(c).or_default().insert(r);
            }
            (puertos, d.pids.clone(), ex)
        };
        let (medidas, ajena, programas, otros, compartida) = app.con_sondeo(|s, programas, estados| {
            let suma = |l: &HashSet<u32>| l.iter().map(|p| s.vram(*p)).sum::<u64>();
            let mut medidas: BTreeMap<String, u32> = BTreeMap::new();
            let mut propios: HashSet<u32> = HashSet::new();
            for (puerto, recurso) in &puertos {
                if let Some(pid) = red::pid_que_escucha(*puerto) {
                    let a = s.arbol(pid);
                    *medidas.entry(recurso.clone()).or_default() += suma(&a) as u32;
                    propios.extend(a);
                }
            }
            for (cliente, (pid, inicio)) in &pids {
                if s.inicio(*pid) != Some(*inicio) {
                    continue;
                }
                let a = s.arbol(*pid);
                if let Some(r) = exclusivos.get(cliente).filter(|r| r.len() == 1).and_then(|r| r.first()) {
                    medidas.insert(r.clone(), suma(&a) as u32);
                }
                propios.extend(a);
            }
            for (p, e) in programas.iter().zip(estados).filter(|(p, _)| CLIENTES.contains(&p.id.as_str())) {
                let _ = p;
                propios.extend(e.procesos.iter().flat_map(|x| s.arbol(x.pid)));
            }
            let ajena = g.usada as i64 - suma(&propios) as i64;
            let de_klab: HashSet<u32> = estados.iter().flat_map(|e| e.procesos.iter().map(|x| x.pid)).collect();
            let otros = s.otros(&de_klab);
            let mut pesan: Vec<(u64, String)> = programas
                .iter()
                .zip(estados)
                .map(|(p, e)| (e.procesos.iter().filter(|x| !propios.contains(&x.pid)).map(|x| x.vram_mb).sum(), p.nombre.clone()))
                .chain(otros.iter().filter(|o| !o.windows).map(|o| (o.vram, o.nombre.clone())))
                .filter(|(v, _)| *v >= 512)
                .collect();
            pesan.sort_by(|a, b| b.cmp(a));
            (medidas, ajena.max(0), pesan.into_iter().take(3).map(|x| x.1).collect::<Vec<_>>(), otros, s.compartida())
        });
        let total = g.total as i64;
        let mut m = json!({ "t": turnos::ahora_unix(), "gpu": g, "grupos": otros.iter().filter(|o| o.vram >= 16 || o.ram >= 64).collect::<Vec<_>>() });
        m["gpu"]["compartida"] = compartida.into();
        let (mib, quien) = {
            let mut d = self.dentro.lock().unwrap();
            d.medidor = Some(m);
            d.tam.observar(&medidas);
            d.arb.medido = d.tam.todos();
            // El menor de las últimas: al cargar o soltar un modelo, las dos medidas no van a la par un momento.
            d.ajenas.push((ajena, programas));
            let sobran = d.ajenas.len().saturating_sub(3);
            d.ajenas.drain(..sobran);
            if d.ajenas.len() < 3 {
                return;
            }
            d.ajenas.iter().min_by_key(|a| a.0).cloned().unwrap_or_default()
        };
        self.con(|a| a.poner_ajena(mib, Some(total), quien));
    }

    // ---------- Para enseñar ----------

    /// Lo que responde `/estado`. `None` si el reparto no es de K-Lab.
    pub fn estado(&self) -> Option<Value> {
        if !self.activo() {
            return None;
        }
        let ahora = self.ahora();
        let d = self.dentro.lock().unwrap();
        let mut v = d.arb.estado();
        v["version"] = env!("CARGO_PKG_VERSION").into();
        v["historial"] = d.arb.historial.ultimos(50).into();
        v["cargados"] = d
            .cargados
            .iter()
            .map(|((dueno, r), c)| {
                let mut x = json!({ "recurso": r, "cliente": (dueno != "*").then_some(dueno), "mib": d.arb.mib(r), "sin_usar_s": (ahora - c.uso).round() });
                if let Fuente::Modelos(m) = &c.fuente {
                    x["modelos"] = m.keys().cloned().collect::<Vec<_>>().into();
                }
                x
            })
            .collect::<Vec<_>>()
            .into();
        v["tamanos"] = turnos::RECURSOS
            .iter()
            .map(|(r, ajuste, comp)| (r.to_string(), json!({ "mib": d.arb.mib(r), "ajuste": ajuste, "compartido": comp, "medido": d.tam.mib(r), "picos": d.tam.picos.get(*r), "ahora": d.tam.actual.get(*r) })))
            .collect::<serde_json::Map<_, _>>()
            .into();
        v["vram_mib"] = d.medidor.as_ref().map_or(Value::Null, |m| m["gpu"]["usada"].clone());
        v["vram_total_mib"] = d.medidor.as_ref().map_or(Value::Null, |m| m["gpu"]["total"].clone());
        v["medidor"] = d.medidor.clone().unwrap_or_default();
        Some(v)
    }

    /// Los minutos sin uso tras los que se descarga un modelo, si no tiene los suyos.
    pub fn sin_uso_min(&self) -> u32 {
        (self.con_leer(|a| a.aj.sin_uso_s) / 60.0).round() as u32
    }

    /// Los ajustes; con `cambios`, antes los cambia y los guarda.
    pub fn ajustes(&self, cambios: Option<&Value>) -> Result<Value, String> {
        if let Some(c) = cambios {
            let aj = self.con(|a| a.aj.aplicar(c).map(|_| a.aj.clone()))?;
            let tmp = self.ajustes.with_extension("tmp");
            std::fs::write(&tmp, serde_json::to_vec_pretty(&aj).map_err(|e| e.to_string())?).and_then(|_| std::fs::rename(&tmp, &self.ajustes)).map_err(|e| format!("no se han podido guardar: {e}"))?;
        }
        serde_json::to_value(&self.dentro.lock().unwrap().arb.aj).map_err(|e| e.to_string())
    }

    /// Olvida lo que ha medido de un recurso: vuelve al tamaño de partida hasta medirlo otra vez.
    pub fn olvidar(&self, recurso: &str) -> Result<(), String> {
        if !turnos::existe(recurso) {
            return Err(format!("recurso desconocido: {recurso}"));
        }
        let mut d = self.dentro.lock().unwrap();
        d.tam.olvidar(recurso);
        d.arb.medido = d.tam.todos();
        Ok(())
    }
}

impl Dentro {
    /// Le dice algo a un programa por su canal. `false` si no tiene ninguno abierto.
    fn decir(&mut self, cliente: &str, aviso: &Value) -> bool {
        self.canales.get(cliente).is_some_and(|l| l.iter().filter(|c| c.1.send(aviso.clone()).is_ok()).count() > 0)
    }

    fn poner(&mut self, k: Clave, fuente: Fuente, si: bool, ahora: f64) {
        if !si {
            self.cargados.remove(&k);
            self.pedidas.remove(&k);
            return;
        }
        let c = self.cargados.entry(k).or_insert_with(|| Cargado { fuente: fuente.clone(), uso: ahora, nuestro: false, usos: HashMap::new() });
        c.fuente = fuente;
    }

    fn necesarias(&self) -> BTreeSet<Clave> {
        self.arb.claves(&self.arb.activos())
    }

    /// Lo que piden los que esperan: no se descarga, que lo van a usar enseguida.
    fn esperadas(&self) -> BTreeSet<Clave> {
        self.arb.claves(&self.arb.turnos.values().filter(|t| t.estado.pendiente()).map(|t| t.id).collect::<Vec<_>>())
    }
}

/// Lo que tiene un rato propio: los modelos de lenguaje, en su archivo, y los programas, en su ficha.
fn ratos(app: &App, modelos: &[(String, String, u16)]) -> BTreeMap<Clave, f64> {
    let pref = app.datos.preferencias();
    let mut v = BTreeMap::new();
    for p in app.manifiestos() {
        let recurso = p.voz.as_ref().and_then(|v| v.recurso.as_deref()).or(p.gpu.iter().map(String::as_str).find(|r| *r == "comfyui"));
        if let (Some(r), Some(m)) = (recurso, pref.programas.get(&p.id).and_then(|c| c.liberar_min)) {
            v.insert(clave("", r), f64::from(m) * 60.0);
        }
    }
    for (recurso, modelo, _) in modelos {
        if app.reposo.fijo(modelo) {
            v.insert(clave("", recurso), 0.0);
        } else if let Some(s) = crate::llm::ttl(app, modelo) {
            v.insert(clave("", recurso), f64::from(s));
        }
    }
    v
}

async fn pedir(f: impl FnOnce() -> bool + Send + 'static) -> bool {
    tokio::task::spawn_blocking(f).await.unwrap_or(false)
}

fn enviar(url: &str, cuerpo: Option<Value>) -> bool {
    crate::gpu::enviar_a(url, cuerpo).inspect_err(|e| eprintln!("no se ha podido descargar ({url}): {e:#}")).is_ok()
}

// ---------- En marcha ----------

/// Los relojes del reparto: caducidades, juegos, lo cargado y la medida. Solo trabajan mientras es de K-Lab.
pub fn arrancar(app: AppHandle) {
    let a = app.clone();
    tauri::async_runtime::spawn(async move {
        let st = a.state::<App>();
        let mut visto = 0;
        loop {
            tokio::time::sleep(Duration::from_millis(200)).await;
            if st.reparto.activo() {
                st.reparto.con_tic(&mut visto);
            }
        }
    });
    let a = app.clone();
    tauri::async_runtime::spawn(async move {
        let st = a.state::<App>();
        let cada = if tiempos_de_prueba().is_some() { Duration::from_millis(100) } else { CADA };
        let mut ultimo: Option<Instant> = None;
        loop {
            let _ = tokio::time::timeout(cada.min(Duration::from_secs(1)), st.reparto.despertar.notified()).await;
            if !st.reparto.activo() {
                continue;
            }
            if ultimo.is_none_or(|u| u.elapsed() >= cada) {
                ultimo = Some(Instant::now());
                st.reparto.sondeo(&st).await;
            }
            for (claves, motivo) in st.reparto.que_sobra() {
                st.reparto.descargar(&st, claves, motivo, false).await;
            }
        }
    });
    let a = app.clone();
    std::thread::spawn(move || {
        let st = a.state::<App>();
        loop {
            std::thread::sleep(CADA);
            if st.reparto.activo() && tiempos_de_prueba().is_none() {
                st.reparto.medir(&st);
                crate::hueco::mirar(&a);
            }
        }
    });
    // Los juegos: en una copia de pruebas no, que la pantalla es la de verdad.
    if !crate::copia_de_pruebas() {
        std::thread::spawn(move || {
            let st = app.state::<App>();
            loop {
                std::thread::sleep(Duration::from_secs(1));
                if st.reparto.activo() {
                    st.reparto.mirar_juegos(&st);
                }
            }
        });
    }
}

impl Reparto {
    /// Caducidades. Solo despierta a los que esperan si algo ha cambiado de verdad.
    fn con_tic(&self, visto: &mut u64) {
        let estados = |a: &Arbitro| a.turnos.values().fold(a.bloqueo.motivo().map_or(0, |m| m.len() as u64), |h, t| h.wrapping_mul(31).wrapping_add(t.id * 16 + t.estado as u64));
        let mut d = self.dentro.lock().unwrap();
        d.arb.tic();
        let ahora = estados(&d.arb);
        drop(d);
        if ahora != *visto {
            *visto = ahora;
            self.con(|_| ());
        }
    }

    fn mirar_juegos(&self, app: &App) {
        let (ahora, delante) = (self.ahora(), juegos::delante());
        let antes = self.dentro.lock().unwrap().arb.bloqueo.juego;
        {
            // Lo medido por `medir`, que se refresca cada 2 s. Antes que el cerrojo del reparto: `medir` los coge en ese orden.
            app.con_medido(|s| {
                let mut d = self.dentro.lock().unwrap();
                let d = &mut *d;
                d.vigia.mirar(&mut d.arb, &delante, ahora, juegos::sigue_abierto, |p| s.uso_gpu(p));
            });
        }
        if self.dentro.lock().unwrap().arb.bloqueo.juego != antes {
            self.con(|_| ());
        }
    }
}

// ---------- Los turnos de la pasarela de modelos ----------

/// Un turno que pide K-Lab por un programa que no lo pide. Se renueva solo y se suelta al acabar.
pub struct TurnoPropio {
    app: AppHandle,
    id: u64,
}

impl TurnoPropio {
    /// Si lo sigue teniendo: otro más urgente se lo puede llevar.
    pub fn activo(&self) -> bool {
        self.app.state::<App>().reparto.estado_de(self.id) == Some(Estado::Activo)
    }
}

impl Drop for TurnoPropio {
    fn drop(&mut self) {
        self.app.state::<App>().reparto.con(|a| a.soltar(self.id));
    }
}

/// `None`: no hace falta o no se puede, y se sigue sin él. No se pide si alguien ya tiene ese recurso: Echo, Radio Slop y
/// los demás piden el suyo antes de llamar, y ponerse a la cola detrás de otro que los espera a ellos los bloquearía a
/// los dos. Con un juego o una pausa tampoco.
pub async fn turno_para(app: &AppHandle, recurso: &str, cliente: &str, prioridad: &str, espera: Duration) -> Option<TurnoPropio> {
    let st = app.state::<App>();
    let r = &st.reparto;
    if !r.activo() {
        return None;
    }
    let id = r.con(|a| {
        if a.bloqueo.motivo().is_some() || a.claves(&a.activos()).contains(&clave("*", recurso)) {
            return None;
        }
        a.crear(cliente, &[recurso.to_string()], prioridad, 60.0, None).ok()
    })?;
    // Al soltarse (también si se deja de esperar), sale de la cola.
    let turno = TurnoPropio { app: app.clone(), id };
    let desde = Instant::now();
    while r.estado_de(id).is_some_and(Estado::pendiente) {
        let queda = espera.checked_sub(desde.elapsed())?;
        r.esperar(id, queda.as_secs_f64().min(10.0)).await;
    }
    if r.estado_de(id) != Some(Estado::Activo) {
        return None;
    }
    mantener(app, id);
    Some(turno)
}

/// Un turno de fondo para una prueba: espera lo que haga falta (también a que acabe un juego o una pausa) mientras `seguir`
/// diga que sí. Sin reparto en marcha no hay a quién pedírselo: `Err`.
pub async fn turno_de_fondo(app: &AppHandle, recursos: &[String], cliente: &str, seguir: impl Fn() -> bool) -> Result<Option<TurnoPropio>, String> {
    let st = app.state::<App>();
    let r = &st.reparto;
    if !r.activo() {
        return Err("K-Lab no está repartiendo la gráfica".into());
    }
    let id = r.con(|a| a.crear(cliente, recursos, "fondo", 600.0, None)).map_err(|e| e.1)?;
    let turno = TurnoPropio { app: app.clone(), id };
    while seguir() {
        match r.estado_de(id) {
            Some(e) if e.pendiente() => r.esperar(id, 1.0).await,
            Some(Estado::Activo) => {
                mantener(app, id);
                return Ok(Some(turno));
            }
            _ => return Err("no se ha podido coger la gráfica".into()),
        }
    }
    Ok(None)
}

/// Renueva un turno hasta que se suelta o se lo quitan.
fn mantener(app: &AppHandle, id: u64) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let st = app.state::<App>();
        // Cuando otro lo necesita se suelta: si hace falta sitio, el reparto descarga el modelo.
        let cada = st.reparto.con_leer(|a| a.aj.tiempos.ttl_s) / 3.0;
        while st.reparto.estado_de(id) == Some(Estado::Activo) {
            st.reparto.con(|a| a.renovar(id));
            st.reparto.esperar(id, cada).await;
        }
        st.reparto.con(|a| a.soltar(id));
    });
}

// ---------- El aviso en pantalla ----------

/// La cuenta atrás de los programas que la piden: si nadie la para, el turno pasa a la cola como cualquier otro.
pub fn avisar(app: &AppHandle, id: u64, cliente: &str) {
    let st = app.state::<App>();
    let s = st.reparto.dentro.lock().unwrap().arb.aj.aviso_s;
    let nombre = st.programa(cliente).map_or_else(|| cliente.to_string(), |p| p.nombre);
    crate::ventana::pequena(app, format!("aviso-{id}"), format!("aviso={id}&s={s}&quien={}", nombre.replace(' ', "%20")), 360.0, 168.0);
    // Si la ventana no contesta, adelante: el aviso es una cortesía.
    let a = app.clone();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(Duration::from_secs(u64::from(s) + 3)).await;
        contestar(&a, id, None);
    });
}

pub fn contestar(app: &AppHandle, id: u64, parado: Option<&str>) {
    app.state::<App>().reparto.con(|a| a.avisado(id, parado));
    if let Some(v) = app.get_webview_window(&format!("aviso-{id}")) {
        let _ = v.close();
    }
}
