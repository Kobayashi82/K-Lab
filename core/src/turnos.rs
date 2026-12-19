//! Los turnos de la gráfica: quién la usa, quién espera y a quién se corta. Sin HTTP ni Windows (viene de GPU Swap).
//!
//! - Un turno pide recursos (qwen4, libra...) con una prioridad: inmediata > rápida > fondo.
//! - Se concede si lo que piden los turnos activos más él cabe en el presupuesto de VRAM. Los recursos compartidos
//!   (Qwen4, ComfyUI) cuentan una vez; los demás, una vez por programa (el Libra de Echo y el de Radio Slop son dos).
//! - El presupuesto solo decide quién va a la vez: lo que pide uno solo entra siempre, aunque lo pase (Windows manda lo
//!   que sobre a la RAM), y mientras tanto no entra nada más.
//! - Si no cabe, lo inmediato y lo rápido cortan a lo de menor prioridad: se le avisa y tiene `gracia_s` para soltar;
//!   después se le quita. Lo de fondo no corta a nadie: espera.
//! - Mientras lo urgente espera a que se suelte lo cortado, lo que necesita queda reservado. Lo de fondo no reserva: lo
//!   pequeño puede colarse.
//! - Lo de fondo, además, espera si otros programas ocupan tanta VRAM que no cabría.
//! - Con un juego o en pausa no se concede nada: lo activo se corta, lo urgente se deniega y lo de fondo espera.
//! - Un turno activo caduca si no se renueva en `ttl_s`; uno en cola, si nadie lo espera en `ttl_espera_s`.

use std::collections::{BTreeMap, BTreeSet, HashMap, VecDeque};
use std::io::Write;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

/// Lo que ocupa cada cosa que se carga en la gráfica: un tamaño de partida (manda lo medido) y si es la misma para
/// todos los programas.
pub const RECURSOS: &[(&str, u32, bool)] = &[
    ("bonsai", 8900, true),
    ("qwen4", 8900, true),
    ("libra", 2000, false),
    ("acestep", 10800, false),
    ("acemusic", 8200, false),
    ("comfyui", 10900, true),
    ("letras", 6600, false),
    // La Libra de K-Lab, la de todos («libra» es el de un programa que lleva el suyo).
    ("voz", 2200, true),
    ("zonos3", 5500, true),
    // Un traductor de Llama-Swap, cuando va en la gráfica.
    ("traductor", 10300, true),
    // Una prueba del Sandbox. Lo que ocupa lo dice él cada vez, según el modelo (`a_medida`).
    ("sandbox", 9000, true),
];

/// Los de todos que atienden a un programa cada vez: dos programas con uno de estos no van a la vez, aunque quepan. Así
/// lo urgente corta a lo de fondo en vez de esperar detrás.
const DE_UNO: &[&str] = &["voz", "zonos3"];

/// Los que van sin nadie más, aunque quepan: lo que mide una prueba no puede depender de lo que haya al lado.
const A_SOLAS: &[&str] = &["sandbox"];

pub fn existe(recurso: &str) -> bool {
    RECURSOS.iter().any(|r| r.0 == recurso)
}

pub fn compartido(recurso: &str) -> bool {
    RECURSOS.iter().any(|r| r.0 == recurso && r.2)
}

const FINALES_S: f64 = 60.0;
const HISTORIAL: usize = 2000;

fn lista(x: &[&str]) -> Vec<String> {
    x.iter().map(|s| s.to_string()).collect()
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Ajustes {
    /// VRAM que pueden sumar los turnos que van a la vez.
    pub presupuesto_mib: u32,
    /// Un modelo que ha usado algún turno se descarga tras este rato sin turnos (0: nunca).
    pub sin_uso_s: f64,
    pub juegos_auto: bool,
    /// Programas a pantalla completa que no son juegos.
    pub juegos_excluir: Vec<String>,
    /// Juegos aunque vayan en ventana.
    pub juegos_siempre: Vec<String>,
    /// Solo bloquean mientras están delante, aunque sigan abiertos.
    pub juegos_solo_delante: Vec<String>,
    /// Un juego solo cuenta si ocupa esta VRAM o usa esto del motor 3D: uno que apenas la usa no estorba a nadie.
    pub juego_vram_mib: u32,
    pub juego_uso: u32,
    pub juego_entrar_s: f64,
    pub juego_salir_s: f64,
    /// La cuenta atrás en pantalla de los programas que la piden.
    pub aviso_s: u32,
    pub aviso_presencia_s: f64,
    pub aviso_tras_min: f64,
    #[serde(skip)]
    pub tiempos: Tiempos,
}

/// Lo que no se ajusta (los tests lo acortan).
#[derive(Debug, Clone, PartialEq)]
pub struct Tiempos {
    pub ttl_s: f64,
    pub ttl_espera_s: f64,
    pub gracia_s: f64,
    /// Lo que dura como mucho cada espera por HTTP.
    pub espera_http_s: f64,
    /// Lo que pueden pasarse otros programas de lo normal sin que frene a lo de fondo.
    pub ajena_margen_mib: i64,
}

impl Default for Tiempos {
    fn default() -> Self {
        Tiempos { ttl_s: 30.0, ttl_espera_s: 30.0, gracia_s: 3.0, espera_http_s: 20.0, ajena_margen_mib: 1024 }
    }
}

impl Default for Ajustes {
    fn default() -> Self {
        Ajustes {
            presupuesto_mib: 11000,
            sin_uso_s: 600.0,
            juegos_auto: true,
            juegos_excluir: lista(&[
                "electron.exe", "chrome.exe", "msedge.exe", "firefox.exe", "brave.exe", "opera.exe", "vivaldi.exe", "vlc.exe", "mpc-hc64.exe", "mpc-be64.exe", "potplayermini64.exe",
                "mpv.exe", "aimp.exe", "music hero.exe", "explorer.exe", "code.exe", "kdesktop.exe", "k-lab.exe", "applicationframehost.exe", "powerpnt.exe", "teams.exe", "snippingtool.exe",
                "telegram.exe", "k-fitness.exe", "k-movies.exe", "k-desktop.exe",
            ]),
            juegos_siempre: Vec::new(),
            juegos_solo_delante: Vec::new(),
            juego_vram_mib: 1500,
            juego_uso: 30,
            juego_entrar_s: 3.0,
            juego_salir_s: 20.0,
            aviso_s: 10,
            aviso_presencia_s: 120.0,
            aviso_tras_min: 10.0,
            tiempos: Tiempos::default(),
        }
    }
}

impl Ajustes {
    /// Cambia los que vengan; si alguno no vale, no cambia nada.
    pub fn aplicar(&mut self, cambios: &Value) -> Result<(), String> {
        let mut todo = serde_json::to_value(&*self).map_err(|e| e.to_string())?;
        for (k, v) in cambios.as_object().ok_or("se esperaba un objeto")? {
            let sitio = todo.get_mut(k).ok_or_else(|| format!("no se puede cambiar: {k}"))?;
            if v.as_f64().is_some_and(|n| n < 0.0) {
                return Err(format!("{k}: no puede ser negativo"));
            }
            *sitio = match v {
                Value::Array(l) => l.iter().filter_map(Value::as_str).map(|s| s.trim().to_lowercase()).filter(|s| !s.is_empty()).collect::<Vec<_>>().into(),
                _ => v.clone(),
            };
        }
        let mut nuevo: Ajustes = serde_json::from_value(todo).map_err(|e| e.to_string())?;
        if !(2000..=24000).contains(&nuevo.presupuesto_mib) {
            return Err("el presupuesto tiene que estar entre 2000 y 24000 MB".into());
        }
        nuevo.tiempos = self.tiempos.clone();
        *self = nuevo;
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Prioridad {
    Inmediata,
    Rapida,
    Fondo,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Estado {
    Esperando,
    Avisando,
    Activo,
    Cancelando,
    Terminado,
    Caducado,
    Cortado,
    Denegado,
}

impl Estado {
    pub fn tiene(self) -> bool {
        matches!(self, Estado::Activo | Estado::Cancelando)
    }
    pub fn acabado(self) -> bool {
        matches!(self, Estado::Terminado | Estado::Caducado | Estado::Cortado | Estado::Denegado)
    }
    /// En la cola o con el aviso en pantalla.
    pub fn pendiente(self) -> bool {
        matches!(self, Estado::Esperando | Estado::Avisando)
    }
}

#[derive(Debug, Clone)]
pub struct Turno {
    pub id: u64,
    pub cliente: String,
    pub necesita: BTreeSet<String>,
    pub prioridad: Prioridad,
    pub estado: Estado,
    pub motivo: Option<String>,
    segundos: f64,
    creado: f64,
    concedido: f64,
    caduca: f64,
    plazo: f64,
    visto: f64,
    /// Cuántos están esperando ahora a que cambie.
    pub escuchando: u32,
    fin: f64,
}

/// Lo que se carga: de quién es (`*`, de todos) y qué.
pub type Clave = (String, String);

pub fn clave(cliente: &str, recurso: &str) -> Clave {
    (if compartido(recurso) { "*" } else { cliente }.to_string(), recurso.to_string())
}

#[derive(Debug, Clone, Default)]
pub struct Bloqueo {
    pub juego: bool,
    pub juego_exe: String,
    pub pausa: bool,
    /// Segundos Unix.
    pub pausa_hasta: Option<f64>,
}

impl Bloqueo {
    pub fn motivo(&self) -> Option<&'static str> {
        if self.juego {
            Some("juego")
        } else if self.pausa {
            Some("pausa")
        } else {
            None
        }
    }
}

/// Lo que ha ido pasando; con archivo, sobrevive a los reinicios.
#[derive(Default)]
pub struct Historial {
    eventos: VecDeque<Value>,
    archivo: Option<PathBuf>,
    escritos: usize,
}

impl Historial {
    pub fn abrir(&mut self, archivo: &Path) {
        if let Ok(t) = std::fs::read_to_string(archivo) {
            let lineas: Vec<&str> = t.lines().collect();
            self.escritos = lineas.len();
            self.eventos = lineas[lineas.len().saturating_sub(HISTORIAL)..].iter().filter_map(|l| serde_json::from_str(l).ok()).collect();
        }
        self.archivo = Some(archivo.into());
        self.apuntar(json!({ "t": ahora_unix(), "evento": "arranque" }));
    }

    pub fn apuntar(&mut self, e: Value) {
        self.eventos.push_back(e);
        while self.eventos.len() > HISTORIAL {
            self.eventos.pop_front();
        }
        let Some(f) = &self.archivo else { return };
        // Que no crezca sin fin: de vez en cuando se queda con lo que hay en memoria.
        let r = if self.escritos >= 2 * HISTORIAL {
            self.escritos = self.eventos.len();
            std::fs::write(f, self.eventos.iter().map(|e| format!("{e}\n")).collect::<String>())
        } else {
            self.escritos += 1;
            std::fs::OpenOptions::new().create(true).append(true).open(f).and_then(|mut a| writeln!(a, "{}", self.eventos[self.eventos.len() - 1]))
        };
        if let Err(e) = r {
            eprintln!("no se ha podido guardar el historial de la gráfica: {e}");
        }
    }

    /// Los últimos, del más nuevo al más viejo.
    pub fn ultimos(&self, n: usize) -> Vec<Value> {
        self.eventos.iter().rev().take(n).cloned().collect()
    }
}

pub fn ahora_unix() -> f64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64())
}

pub struct Arbitro {
    pub aj: Ajustes,
    pub turnos: BTreeMap<u64, Turno>,
    pub bloqueo: Bloqueo,
    pub historial: Historial,
    /// El pico medido de cada recurso, si lo hay.
    pub medido: HashMap<String, u32>,
    /// Lo que va a ocupar un recurso que cambia de una vez a otra; manda sobre lo medido.
    pub a_medida: HashMap<String, u32>,
    /// Lo que hay que decir a los programas por su canal.
    pub avisos: Vec<(String, Value)>,
    reloj: Box<dyn Fn() -> f64 + Send + Sync>,
    siguiente: u64,
    ultimo_uso: HashMap<String, f64>,
    ajena_mib: i64,
    ajena_programas: Vec<String>,
    total_mib: Option<i64>,
}

impl Arbitro {
    pub fn new(aj: Ajustes, reloj: impl Fn() -> f64 + Send + Sync + 'static) -> Self {
        Arbitro {
            aj,
            turnos: BTreeMap::new(),
            bloqueo: Bloqueo::default(),
            historial: Historial::default(),
            medido: HashMap::new(),
            a_medida: HashMap::new(),
            avisos: Vec::new(),
            reloj: Box::new(reloj),
            siguiente: 1,
            ultimo_uso: HashMap::new(),
            ajena_mib: 0,
            ajena_programas: Vec::new(),
            total_mib: None,
        }
    }

    pub fn ahora(&self) -> f64 {
        (self.reloj)()
    }

    /// Caducidades, plazos de corte y fin de la pausa con tiempo.
    pub fn tic(&mut self) {
        let ahora = self.ahora();
        for id in self.turnos.keys().copied().collect::<Vec<_>>() {
            let t = &self.turnos[&id];
            match t.estado {
                Estado::Activo if ahora > t.caduca => self.acabar(id, Estado::Caducado, Some("sin renovar".into())),
                Estado::Cancelando if ahora > t.plazo.min(t.caduca) => self.acabar(id, Estado::Cortado, t.motivo.clone()),
                Estado::Esperando if t.escuchando == 0 && ahora - t.visto > self.aj.tiempos.ttl_espera_s => self.acabar(id, Estado::Caducado, Some("nadie esperaba".into())),
                e if e.acabado() && ahora - t.fin > FINALES_S => {
                    self.turnos.remove(&id);
                }
                _ => {}
            }
        }
        if self.bloqueo.pausa_hasta.is_some_and(|h| ahora_unix() >= h) {
            self.reanudar();
        }
    }

    /// `Err((409, motivo))` si se deniega; `Err((400, ...))` si está mal pedido. `inactivo_s`: lo que hace que nadie toca
    /// el PC, si el programa pide avisar en pantalla.
    pub fn crear(&mut self, cliente: &str, necesita: &[String], prioridad: &str, segundos: f64, inactivo_s: Option<f64>) -> Result<u64, (u16, String)> {
        let mal = |t: String| Err((400, t));
        if cliente.is_empty() {
            return mal("falta el cliente".into());
        }
        let Ok(prioridad) = serde_json::from_value::<Prioridad>(prioridad.into()) else { return mal(format!("prioridad desconocida: {prioridad}")) };
        if necesita.is_empty() {
            return mal("hay que decir qué recursos necesita".into());
        }
        if let Some(r) = necesita.iter().find(|r| !existe(r)) {
            return mal(format!("recursos desconocidos: {r}"));
        }
        if let Some(m) = self.bloqueo.motivo().filter(|_| prioridad != Prioridad::Fondo) {
            return Err((409, m.into()));
        }
        let (ahora, id) = (self.ahora(), self.siguiente);
        self.siguiente += 1;
        let avisar = inactivo_s.is_some_and(|s| s <= self.aj.aviso_presencia_s && self.ultimo_uso.get(cliente).is_none_or(|u| ahora - u > self.aj.aviso_tras_min * 60.0));
        self.turnos.insert(
            id,
            Turno {
                id,
                cliente: cliente.into(),
                necesita: necesita.iter().cloned().collect(),
                prioridad,
                estado: if avisar { Estado::Avisando } else { Estado::Esperando },
                motivo: None,
                segundos,
                creado: ahora,
                concedido: 0.0,
                caduca: 0.0,
                plazo: 0.0,
                visto: ahora,
                escuchando: 0,
                fin: 0.0,
            },
        );
        self.apuntar("pide", id, None);
        if avisar {
            self.apuntar("aviso", id, None);
        } else {
            self.repartir();
        }
        Ok(id)
    }

    /// Acabó la cuenta atrás: adelante, o `cancelado` / `pospuesto`.
    pub fn avisado(&mut self, id: u64, parado: Option<&str>) {
        if !self.turnos.get(&id).is_some_and(|t| t.estado == Estado::Avisando) {
            return;
        }
        if let Some(m) = parado {
            return self.acabar(id, Estado::Denegado, Some(m.into()));
        }
        let ahora = self.ahora();
        let t = self.turnos.get_mut(&id).expect("recién mirado");
        (t.estado, t.visto) = (Estado::Esperando, ahora);
        self.repartir();
    }

    /// Alguien deja de esperar a que cambie.
    pub fn deja_de_escuchar(&mut self, id: u64) {
        let ahora = self.ahora();
        if let Some(t) = self.turnos.get_mut(&id) {
            t.escuchando = t.escuchando.saturating_sub(1);
            t.visto = ahora;
        }
    }

    pub fn renovar(&mut self, id: u64) {
        let hasta = self.ahora() + self.aj.tiempos.ttl_s;
        if let Some(t) = self.turnos.get_mut(&id).filter(|t| t.estado.tiene()) {
            t.caduca = hasta;
        }
    }

    pub fn soltar(&mut self, id: u64) {
        match self.turnos.get(&id).map(|t| t.estado) {
            Some(Estado::Activo) => self.acabar(id, Estado::Terminado, None),
            Some(Estado::Cancelando) => self.acabar(id, Estado::Terminado, Some("cortado a tiempo".into())),
            Some(e) if e.pendiente() => self.acabar(id, Estado::Terminado, Some("dejó la cola".into())),
            _ => {}
        }
    }

    pub fn pausar(&mut self, minutos: Option<f64>) {
        self.bloqueo.pausa = true;
        self.bloqueo.pausa_hasta = minutos.filter(|m| *m > 0.0).map(|m| ahora_unix() + m * 60.0);
        self.historial.apuntar(json!({ "t": ahora_unix(), "evento": "pausa", "minutos": minutos }));
        self.bloquear();
    }

    pub fn reanudar(&mut self) {
        if self.bloqueo.pausa {
            (self.bloqueo.pausa, self.bloqueo.pausa_hasta) = (false, None);
            self.historial.apuntar(json!({ "t": ahora_unix(), "evento": "reanuda" }));
            self.repartir();
        }
    }

    pub fn poner_juego(&mut self, hay: bool, exe: &str) {
        if hay == self.bloqueo.juego {
            return;
        }
        (self.bloqueo.juego, self.bloqueo.juego_exe) = (hay, if hay { exe.into() } else { String::new() });
        self.historial.apuntar(json!({ "t": ahora_unix(), "evento": if hay { "juego" } else { "fin_juego" }, "motivo": (!exe.is_empty()).then_some(exe) }));
        if hay { self.bloquear() } else { self.repartir() }
    }

    /// Lo que ocupan los programas que no piden turno, Windows incluido.
    pub fn poner_ajena(&mut self, mib: i64, total: Option<i64>, programas: Vec<String>) {
        (self.ajena_mib, self.total_mib, self.ajena_programas) = (mib, total, programas);
        self.repartir();
    }

    // ---------- Para enseñar ----------

    pub fn posicion(&self, id: u64) -> Option<usize> {
        self.cola().iter().position(|x| *x == id).map(|i| i + 1)
    }

    fn cola(&self) -> Vec<u64> {
        let mut v: Vec<&Turno> = self.turnos.values().filter(|t| t.estado == Estado::Esperando).collect();
        v.sort_by(|a, b| a.prioridad.cmp(&b.prioridad).then(a.creado.total_cmp(&b.creado)).then(a.id.cmp(&b.id)));
        v.iter().map(|t| t.id).collect()
    }

    /// Los turnos que llevan en la cola al menos estos segundos, sin los de fondo, que no tienen prisa: cuál es y de quién.
    pub fn llevan_esperando(&self, s: f64) -> Vec<(u64, String)> {
        let ahora = self.ahora();
        self.turnos.values().filter(|t| t.estado == Estado::Esperando && t.prioridad != Prioridad::Fondo && ahora - t.creado >= s).map(|t| (t.id, t.cliente.clone())).collect()
    }

    pub fn activos(&self) -> Vec<u64> {
        self.turnos.values().filter(|t| t.estado.tiene()).map(|t| t.id).collect()
    }

    pub fn estado(&self) -> Value {
        let describir = |l: Vec<u64>| l.into_iter().map(|i| self.describir(i)).collect::<Vec<_>>();
        json!({
            "bloqueo": self.bloqueo.motivo(),
            "juego_exe": Some(&self.bloqueo.juego_exe).filter(|e| !e.is_empty()),
            "pausa_hasta": self.bloqueo.pausa_hasta,
            "presupuesto_mib": self.aj.presupuesto_mib,
            "ajena_mib": self.ajena_mib,
            "en_uso_mib": self.suma(&self.claves(&self.activos())),
            "activos": describir(self.activos()),
            "avisando": describir(self.turnos.values().filter(|t| t.estado == Estado::Avisando).map(|t| t.id).collect()),
            "cola": describir(self.cola()),
        })
    }

    pub fn describir(&self, id: u64) -> Value {
        let Some(t) = self.turnos.get(&id) else { return Value::Null };
        let ahora = self.ahora();
        let r1 = |x: f64| (x * 10.0).round() / 10.0;
        let mut d = json!({ "id": format!("t{id}"), "cliente": t.cliente, "necesita": t.necesita, "prioridad": t.prioridad, "estado": t.estado, "segundos": t.segundos });
        if t.estado.tiene() {
            d["caduca_en"] = r1(t.caduca - ahora).into();
            d["renovar_cada"] = r1(self.aj.tiempos.ttl_s / 3.0).into();
            d["lleva"] = r1(ahora - t.concedido).into();
        }
        if t.estado == Estado::Avisando {
            d["empieza_en"] = r1((t.creado + f64::from(self.aj.aviso_s) - ahora).max(0.0)).into();
        }
        if t.estado == Estado::Cancelando {
            d["cancelar"] = true.into();
            d["plazo_en"] = r1(t.plazo - ahora).into();
        }
        if t.estado == Estado::Esperando {
            d["posicion"] = self.posicion(id).into();
            if self.bloqueo.motivo().is_none() && self.falta_por_ajena(&self.activos(), id) {
                d["espera_vram"] = json!({ "mib": self.ajena_mib, "programas": self.ajena_programas });
            }
        }
        if let Some(m) = &t.motivo {
            d["motivo"] = m.as_str().into();
        }
        d
    }

    // ---------- El reparto ----------

    pub fn claves(&self, ids: &[u64]) -> BTreeSet<Clave> {
        ids.iter().filter_map(|i| self.turnos.get(i)).flat_map(|t| t.necesita.iter().map(|r| clave(&t.cliente, r))).collect()
    }

    /// Lo que ocupa un recurso: el pico medido en sus últimas cargas o, si aún no hay, el de partida.
    pub fn mib(&self, recurso: &str) -> u32 {
        self.a_medida.get(recurso).or_else(|| self.medido.get(recurso)).copied().unwrap_or_else(|| RECURSOS.iter().find(|r| r.0 == recurso).map_or(0, |r| r.1))
    }

    pub fn suma(&self, claves: &BTreeSet<Clave>) -> i64 {
        claves.iter().map(|(_, r)| i64::from(self.mib(r))).sum()
    }

    /// Si dos programas piden lo que solo atiende a uno.
    fn se_estorban(&self, ids: &[u64]) -> bool {
        let solo = |i: &u64| self.turnos.get(i).is_some_and(|t| A_SOLAS.iter().any(|r| t.necesita.contains(*r)));
        (ids.len() > 1 && ids.iter().any(solo)) || DE_UNO.iter().any(|r| ids.iter().filter_map(|i| self.turnos.get(i)).filter(|t| t.necesita.contains(*r)).map(|t| &t.cliente).collect::<BTreeSet<_>>().len() > 1)
    }

    fn cabe(&self, ids: &[u64]) -> bool {
        if self.se_estorban(ids) {
            return false;
        }
        let c = self.claves(ids);
        // Lo de uno solo cabe siempre; y los que usan parte de eso mismo no añaden nada.
        self.suma(&c) <= i64::from(self.aj.presupuesto_mib) || ids.iter().any(|i| self.claves(&[*i]) == c)
    }

    fn falta_por_ajena(&self, activos: &[u64], id: u64) -> bool {
        let Some(total) = self.total_mib else { return false };
        if self.turnos[&id].prioridad != Prioridad::Fondo {
            return false;
        }
        let (usadas, suyas) = (self.claves(activos), self.claves(&[id]));
        if suyas.is_subset(&usadas) {
            return false;
        }
        let presupuesto = i64::from(self.aj.presupuesto_mib);
        let extra = self.ajena_mib - (total - presupuesto).max(0);
        extra > self.aj.tiempos.ajena_margen_mib && self.suma(&usadas.union(&suyas).cloned().collect()) + extra > presupuesto
    }

    pub fn repartir(&mut self) {
        let cola = self.cola();
        if let Some(m) = self.bloqueo.motivo() {
            for id in cola {
                if self.turnos[&id].prioridad != Prioridad::Fondo {
                    self.acabar(id, Estado::Denegado, Some(m.into()));
                }
            }
            return;
        }
        let mut activos = self.activos();
        let mut reservado: Vec<u64> = Vec::new();
        for id in cola {
            if self.falta_por_ajena(&activos, id) {
                continue;
            }
            let con = |base: &[u64]| [base, &reservado, &[id]].concat();
            if self.cabe(&con(&activos)) {
                self.conceder(id);
                activos.push(id);
                continue;
            }
            let prioridad = self.turnos[&id].prioridad;
            if prioridad == Prioridad::Fondo {
                continue; // espera sin reservar ni cortar
            }
            // Lo que ya se está cortando se irá; si con eso basta, a esperar.
            let mut quedan: Vec<u64> = activos.iter().copied().filter(|a| self.turnos[a].estado == Estado::Activo).collect();
            if !self.cabe(&con(&quedan)) {
                // Primero lo menos prioritario y, dentro de eso, lo que acaba de empezar.
                let mut posibles: Vec<u64> = quedan.iter().copied().filter(|a| self.turnos[a].prioridad > prioridad).collect();
                posibles.sort_by(|a, b| (self.turnos[b].prioridad.cmp(&self.turnos[a].prioridad)).then(self.turnos[b].concedido.total_cmp(&self.turnos[a].concedido)));
                let mut victimas = Vec::new();
                for v in posibles {
                    victimas.push(v);
                    quedan.retain(|x| *x != v);
                    if self.cabe(&con(&quedan)) {
                        let nivel = if prioridad == Prioridad::Inmediata { "inmediata" } else { "rapida" };
                        let motivo = format!("cortado por {} ({nivel})", self.turnos[&id].cliente);
                        for v in victimas {
                            self.cancelar(v, &motivo);
                        }
                        break;
                    }
                }
            }
            reservado.push(id);
        }
    }

    fn bloquear(&mut self) {
        let m = self.bloqueo.motivo().unwrap_or_default();
        for id in self.activos() {
            if self.turnos[&id].estado == Estado::Activo {
                self.cancelar(id, m);
            }
        }
        self.repartir();
    }

    fn conceder(&mut self, id: u64) {
        let (ahora, ttl) = (self.ahora(), self.aj.tiempos.ttl_s);
        let t = self.turnos.get_mut(&id).expect("está en la cola");
        (t.estado, t.concedido, t.caduca) = (Estado::Activo, ahora, ahora + ttl);
        let c = t.cliente.clone();
        self.ultimo_uso.insert(c, ahora);
        self.apuntar("concede", id, None);
    }

    fn cancelar(&mut self, id: u64, motivo: &str) {
        let plazo = self.ahora() + self.aj.tiempos.gracia_s;
        let t = self.turnos.get_mut(&id).expect("está activo");
        (t.estado, t.motivo, t.plazo) = (Estado::Cancelando, Some(motivo.into()), plazo);
        let aviso = (t.cliente.clone(), json!({ "tipo": "cancela", "turno": format!("t{id}"), "motivo": motivo }));
        self.avisos.push(aviso);
        self.apuntar("cancela", id, Some(motivo));
    }

    fn acabar(&mut self, id: u64, estado: Estado, motivo: Option<String>) {
        let ahora = self.ahora();
        let Some(t) = self.turnos.get_mut(&id) else { return };
        let tenia = t.estado.tiene().then(|| t.cliente.clone());
        (t.estado, t.fin) = (estado, ahora);
        if motivo.is_some() {
            t.motivo = motivo.clone();
        }
        if let Some(c) = tenia {
            self.ultimo_uso.insert(c, ahora);
        }
        let evento = serde_json::to_value(estado).ok().and_then(|v| v.as_str().map(str::to_string)).unwrap_or_default();
        self.apuntar(&evento, id, motivo.as_deref());
        if estado != Estado::Denegado {
            self.repartir();
        }
    }

    fn apuntar(&mut self, evento: &str, id: u64, motivo: Option<&str>) {
        let t = &self.turnos[&id];
        let mut e = json!({ "t": ahora_unix(), "evento": evento, "turno": format!("t{id}"), "cliente": t.cliente, "prioridad": t.prioridad, "necesita": t.necesita });
        if let Some(m) = motivo {
            e["motivo"] = m.into();
        }
        self.historial.apuntar(e);
    }
}

// ---------- Tamaños aprendidos ----------

/// Las cargas que se recuerdan de cada recurso.
const PICOS: usize = 5;
/// Menos que esto no es un modelo cargado (restos, el contexto de CUDA).
const MIN_CARGA_MIB: u32 = 256;

/// El pico de cada carga de cada recurso. Manda el mayor de las últimas.
#[derive(Default)]
pub struct Tamanos {
    archivo: Option<PathBuf>,
    pub picos: BTreeMap<String, Vec<u32>>,
    pub actual: BTreeMap<String, u32>,
}

impl Tamanos {
    pub fn abrir(archivo: &Path) -> Self {
        let picos = std::fs::read(archivo)
            .ok()
            .and_then(|b| serde_json::from_slice::<BTreeMap<String, Value>>(&b).ok())
            .unwrap_or_default()
            .into_iter()
            .map(|(r, v)| (r, v["picos"].as_array().into_iter().flatten().filter_map(Value::as_u64).map(|x| x as u32).collect()))
            .collect();
        Tamanos { archivo: Some(archivo.into()), picos, actual: BTreeMap::new() }
    }

    /// Lo que ocupa ahora cada recurso que se puede medir sin dudas. El que ya no está cierra su carga.
    pub fn observar(&mut self, medidas: &BTreeMap<String, u32>) {
        for (r, mib) in medidas.iter().filter(|(_, m)| **m >= MIN_CARGA_MIB) {
            let a = self.actual.entry(r.clone()).or_default();
            *a = (*a).max(*mib);
        }
        let cerradas: Vec<String> = self.actual.keys().filter(|r| medidas.get(*r).is_none_or(|m| *m < MIN_CARGA_MIB)).cloned().collect();
        for r in &cerradas {
            let pico = self.actual.remove(r).unwrap_or_default();
            let l = self.picos.entry(r.clone()).or_default();
            l.push(pico);
            l.drain(..l.len().saturating_sub(PICOS));
        }
        if !cerradas.is_empty() {
            self.guardar();
        }
    }

    pub fn mib(&self, recurso: &str) -> Option<u32> {
        self.picos.get(recurso).into_iter().flatten().chain(self.actual.get(recurso)).max().copied()
    }

    pub fn todos(&self) -> HashMap<String, u32> {
        self.picos.keys().chain(self.actual.keys()).filter_map(|r| Some((r.clone(), self.mib(r)?))).collect()
    }

    pub fn olvidar(&mut self, recurso: &str) {
        self.picos.remove(recurso);
        self.actual.remove(recurso);
        self.guardar();
    }

    fn guardar(&self) {
        let Some(f) = &self.archivo else { return };
        let d: BTreeMap<&String, Value> = self.picos.iter().filter(|(_, v)| !v.is_empty()).map(|(r, v)| (r, json!({ "picos": v }))).collect();
        let tmp = f.with_extension("tmp");
        if let Err(e) = std::fs::write(&tmp, serde_json::to_vec_pretty(&d).unwrap_or_default()).and_then(|_| std::fs::rename(&tmp, f)) {
            eprintln!("no se han podido guardar los tamaños medidos: {e}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};

    /// Un árbitro con el reloj en la mano.
    struct A(Arbitro, Arc<Mutex<f64>>);

    impl A {
        fn new() -> A {
            let r = Arc::new(Mutex::new(0.0));
            let x = r.clone();
            let mut a = A(Arbitro::new(Ajustes::default(), move || *x.lock().unwrap()), r);
            a.0.aj.tiempos = Tiempos { ttl_s: 5.0, ttl_espera_s: 5.0, gracia_s: 0.3, ..Default::default() };
            a
        }
        fn medido(mut self, m: &[(&str, u32)]) -> A {
            self.0.medido = m.iter().map(|(r, x)| (r.to_string(), *x)).collect();
            self
        }
        fn pide(&mut self, c: &str, n: &[&str], p: &str) -> u64 {
            self.0.crear(c, &lista(n), p, 60.0, None).unwrap()
        }
        fn e(&self, id: u64) -> Estado {
            self.0.turnos[&id].estado
        }
        fn pasa(&mut self, s: f64) {
            *self.1.lock().unwrap() += s;
            self.0.tic();
        }
    }
    use Estado::*;

    #[test]
    fn validacion() {
        let mut a = A::new();
        for (n, p) in [(&[][..], "inmediata"), (&["gpt5"][..], "inmediata"), (&["bonsai"][..], "ya")] {
            assert_eq!(a.0.crear("echo", &lista(n), p, 60.0, None).unwrap_err().0, 400);
        }
    }

    #[test]
    fn la_voz_de_uno_en_uno() {
        let mut a = A::new();
        let (radio, otro) = (a.pide("radio-slop", &["voz"], "fondo"), a.pide("k-fitness", &["voz"], "fondo"));
        assert_eq!((a.e(radio), a.e(otro)), (Activo, Esperando));
        // Echo corta a la radio, con sitio de sobra; y mientras la tiene, los demás esperan.
        let echo = a.pide("echo", &["voz"], "inmediata");
        assert_eq!((a.e(radio), a.e(echo)), (Cancelando, Esperando));
        a.0.soltar(radio);
        assert_eq!((a.e(echo), a.e(otro)), (Activo, Esperando));
        // Un mismo programa puede tener dos turnos.
        let mas = a.pide("echo", &["voz"], "rapida");
        assert_eq!(a.e(mas), Activo);
        a.0.soltar(echo);
        a.0.soltar(mas);
        assert_eq!(a.e(otro), Activo);
    }

    #[test]
    fn una_prueba_va_a_solas() {
        let mut a = A::new();
        a.0.a_medida.insert("sandbox".into(), 3000);
        assert_eq!(a.0.mib("sandbox"), 3000);
        let (s, radio) = (a.pide("Sandbox", &["sandbox"], "fondo"), a.pide("radio-slop", &["voz"], "fondo"));
        assert_eq!((a.e(s), a.e(radio)), (Activo, Esperando)); // cabrían los dos
        let echo = a.pide("echo", &["voz"], "rapida");
        assert_eq!((a.e(s), a.e(echo)), (Cancelando, Esperando));
        a.0.soltar(s);
        assert_eq!(a.e(echo), Activo);
        // Tampoco entra a medio usar otro lo mismo que él.
        a.0.a_medida.insert("sandbox".into(), 0);
        let s = a.pide("Sandbox", &["sandbox", "voz"], "fondo");
        assert_eq!(a.e(s), Esperando);
    }

    #[test]
    fn mas_grande_que_el_presupuesto() {
        let mut a = A::new().medido(&[("qwen4", 8694), ("libra", 2361), ("comfyui", 11405)]);
        let comfy = a.pide("anyone", &["comfyui"], "fondo");
        let libra = a.pide("radio-slop", &["libra"], "fondo");
        assert_eq!((a.e(comfy), a.e(libra)), (Activo, Esperando));
        let echo = a.pide("echo", &["qwen4", "libra"], "inmediata"); // 11 055: corta a ComfyUI y entra sola
        assert_eq!((a.e(comfy), a.e(echo)), (Cancelando, Esperando));
        a.0.soltar(comfy);
        assert_eq!((a.e(echo), a.e(libra)), (Activo, Esperando));
        let otro = a.pide("anyone", &["qwen4"], "rapida"); // el mismo Qwen4 no añade nada
        assert_eq!(a.e(otro), Activo);
        a.0.soltar(echo);
        assert_eq!(a.e(libra), Esperando);
    }

    #[test]
    fn grande_con_parte_ya_en_uso() {
        let mut a = A::new().medido(&[("qwen4", 8694), ("libra", 2361)]);
        let radio = a.pide("radio-slop", &["qwen4"], "fondo");
        let echo = a.pide("echo", &["qwen4", "libra"], "inmediata");
        assert_eq!((a.e(radio), a.e(echo)), (Activo, Activo));
    }

    #[test]
    fn compartido_y_libra_por_programa() {
        let mut a = A::new();
        for (c, p) in [("radio-slop", "fondo"), ("anyone", "rapida"), ("echo", "inmediata")] {
            let t = a.pide(c, &["bonsai"], p);
            assert_eq!(a.e(t), Activo);
        }
        let t = a.pide("echo", &["bonsai", "libra"], "inmediata");
        assert_eq!(a.e(t), Activo);

        let mut a = A::new();
        let radio = a.pide("radio-slop", &["libra"], "fondo");
        let echo = a.pide("echo", &["bonsai", "libra"], "inmediata");
        assert_eq!((a.e(radio), a.e(echo)), (Cancelando, Esperando));
        a.0.soltar(radio);
        assert_eq!(a.e(echo), Activo);
        assert_eq!(a.0.estado()["en_uso_mib"], 10900);
    }

    #[test]
    fn fondo_espera_y_no_corta() {
        let mut a = A::new();
        let ace = a.pide("radio-slop", &["acestep"], "fondo");
        let bonsai = a.pide("anyone", &["bonsai"], "fondo");
        assert_eq!((a.e(ace), a.e(bonsai)), (Activo, Esperando));
        a.0.soltar(ace);
        assert_eq!(a.e(bonsai), Activo);
    }

    #[test]
    fn rapida_corta_fondo_y_se_avisa() {
        let mut a = A::new();
        let ace = a.pide("radio-slop", &["acestep"], "fondo");
        let any = a.pide("anyone", &["bonsai"], "rapida");
        let otro = a.pide("radio-slop", &["bonsai"], "fondo");
        assert_eq!((a.e(ace), a.e(any)), (Cancelando, Esperando));
        assert_eq!(a.0.turnos[&ace].motivo.as_deref(), Some("cortado por anyone (rapida)"));
        assert_eq!(a.0.avisos, [("radio-slop".to_string(), json!({ "tipo": "cancela", "turno": "t1", "motivo": "cortado por anyone (rapida)" }))]);
        a.0.soltar(ace);
        assert_eq!((a.e(ace), a.e(any), a.e(otro)), (Terminado, Activo, Activo)); // Bonsai es compartido: pasan los dos
    }

    #[test]
    fn corte_forzado_al_pasar_la_gracia() {
        let mut a = A::new();
        let ace = a.pide("radio-slop", &["acestep"], "fondo");
        let echo = a.pide("echo", &["bonsai", "libra"], "inmediata");
        a.pasa(0.2);
        assert_eq!(a.e(echo), Esperando);
        a.pasa(0.2);
        assert_eq!((a.e(ace), a.e(echo)), (Cortado, Activo));
    }

    #[test]
    fn rapida_no_corta_a_echo_pero_echo_a_ella_si() {
        let mut a = A::new();
        let echo = a.pide("echo", &["bonsai", "libra"], "inmediata");
        let img = a.pide("anyone", &["comfyui"], "rapida");
        a.pasa(0.5);
        assert_eq!((a.e(echo), a.e(img)), (Activo, Esperando));
        a.0.soltar(echo);
        let echo = a.pide("echo", &["bonsai"], "inmediata");
        assert_eq!((a.e(img), a.e(echo)), (Cancelando, Esperando));
    }

    #[test]
    fn reserva_para_lo_urgente() {
        let mut a = A::new();
        let libra = a.pide("radio-slop", &["libra"], "fondo");
        let img = a.pide("anyone", &["comfyui"], "rapida");
        assert_eq!(a.e(libra), Cancelando);
        let otro = a.pide("echo", &["libra"], "fondo"); // 2 + 2 GB cabría, pero con ComfyUI no
        assert_eq!(a.e(otro), Esperando);
        a.0.soltar(libra);
        assert_eq!((a.e(img), a.e(otro)), (Activo, Esperando));
    }

    #[test]
    fn orden_por_prioridad() {
        let mut a = A::new();
        let ace = a.pide("radio-slop", &["acestep"], "fondo");
        let fondo = a.pide("anyone", &["comfyui"], "fondo");
        let rapida = a.pide("anyone", &["bonsai"], "rapida");
        assert_eq!((a.0.posicion(rapida), a.0.posicion(fondo)), (Some(1), Some(2)));
        a.0.soltar(ace);
        assert_eq!((a.e(rapida), a.e(fondo)), (Activo, Esperando));
    }

    #[test]
    fn caducidades() {
        let mut a = A::new();
        let t = a.pide("radio-slop", &["acestep"], "fondo");
        let cola = a.pide("anyone", &["bonsai"], "fondo");
        a.0.turnos.get_mut(&cola).unwrap().escuchando = 1;
        for _ in 0..4 {
            a.pasa(3.0);
            a.0.renovar(t);
        }
        assert_eq!((a.e(t), a.e(cola)), (Activo, Esperando)); // renovado, y con alguien esperando
        a.pasa(5.1);
        assert_eq!((a.e(t), a.e(cola)), (Caducado, Activo));
        let nadie = a.pide("radio-slop", &["acestep"], "fondo");
        a.0.renovar(cola);
        a.pasa(4.0);
        a.0.renovar(cola);
        a.pasa(1.5);
        assert_eq!(a.e(nadie), Caducado);
        a.0.soltar(cola);
        a.pasa(61.0);
        assert!(a.0.turnos.is_empty());
    }

    #[test]
    fn pausa() {
        let mut a = A::new();
        let activo = a.pide("radio-slop", &["bonsai"], "fondo");
        a.0.pausar(None);
        assert_eq!(a.e(activo), Cancelando);
        assert_eq!(a.0.crear("echo", &lista(&["bonsai"]), "inmediata", 1.0, None), Err((409, "pausa".into())));
        let fondo = a.pide("anyone", &["bonsai"], "fondo");
        a.pasa(0.5);
        assert_eq!(a.e(fondo), Esperando);
        a.0.reanudar();
        assert_eq!(a.e(fondo), Activo);
        a.0.pausar(Some(1e-9)); // con tiempo: se acaba sola
        a.pasa(0.1);
        assert_eq!(a.0.bloqueo.motivo(), None);
    }

    #[test]
    fn juego_deniega_lo_urgente() {
        let mut a = A::new();
        let ace = a.pide("radio-slop", &["acestep"], "fondo");
        let any = a.pide("anyone", &["bonsai"], "rapida");
        let fondo = a.pide("anyone", &["comfyui"], "fondo");
        a.0.poner_juego(true, "game.exe");
        assert_eq!((a.e(ace), a.e(any), a.e(fondo)), (Cancelando, Denegado, Esperando));
        assert_eq!(a.0.turnos[&any].motivo.as_deref(), Some("juego"));
        a.0.poner_juego(false, "");
        a.pasa(0.5);
        assert_eq!(a.e(fondo), Activo);
    }

    #[test]
    fn vram_ocupada_por_otros() {
        let mut a = A::new().medido(&[("acemusic", 8044), ("comfyui", 11405), ("qwen4", 8694)]);
        a.0.poner_ajena(6000, Some(12282), vec!["Blender".into()]);
        let radio = a.pide("radio-slop", &["acemusic"], "fondo");
        assert_eq!(a.e(radio), Esperando);
        assert_eq!(a.0.describir(radio)["espera_vram"], json!({ "mib": 6000, "programas": ["Blender"] }));
        let echo = a.pide("echo", &["qwen4"], "inmediata");
        let any = a.pide("anyone", &["qwen4"], "fondo"); // ya está en marcha: no añade nada
        assert_eq!((a.e(echo), a.e(any)), (Activo, Activo));
        a.0.soltar(echo);
        a.0.soltar(any);
        assert_eq!(a.e(radio), Esperando);
        a.0.poner_ajena(1900, Some(12282), vec![]);
        assert_eq!(a.e(radio), Activo);
        a.0.soltar(radio);
        let img = a.pide("anyone", &["comfyui"], "fondo"); // llena la gráfica, con lo normal de Windows
        assert_eq!(a.e(img), Activo);
    }

    #[test]
    fn aviso_en_pantalla() {
        let mut a = A::new();
        let pide = |a: &mut A, inactivo| a.0.crear("anyone", &lista(&["bonsai"]), "fondo", 1.0, Some(inactivo)).unwrap();
        let t = pide(&mut a, 0.0);
        assert_eq!(a.e(t), Avisando);
        a.0.avisado(t, None);
        assert_eq!(a.e(t), Activo);
        a.0.soltar(t);
        let t = pide(&mut a, 0.0); // la acaba de usar: no se avisa
        assert_eq!(a.e(t), Activo);
        a.0.soltar(t);
        a.pasa(601.0);
        let t = pide(&mut a, 999.0); // no hay nadie delante
        assert_eq!(a.e(t), Activo);
        a.0.soltar(t);
        a.pasa(601.0);
        let t = pide(&mut a, 0.0);
        a.0.avisado(t, Some("pospuesto"));
        assert_eq!((a.e(t), a.0.turnos[&t].motivo.as_deref()), (Denegado, Some("pospuesto")));
        let t = pide(&mut a, 0.0);
        a.0.soltar(t);
        a.0.avisado(t, None); // lo soltaron mientras tanto
        assert_eq!(a.e(t), Terminado);
    }

    #[test]
    fn ajustes() {
        let mut a = Ajustes::default();
        a.aplicar(&json!({ "presupuesto_mib": 10500, "juegos_siempre": ["Game.EXE", " "] })).unwrap();
        assert_eq!((a.presupuesto_mib, a.juegos_siempre.clone()), (10500, vec!["game.exe".to_string()]));
        let antes = a.clone();
        for malo in [json!({ "presupuesto_mib": 50 }), json!({ "ttl_s": 1 }), json!({ "juegos_auto": "si" }), json!({ "recursos": {} }), json!({ "aviso_s": -1 }), json!({ "presupuesto_mib": 9000, "x": 1 })] {
            assert!(a.aplicar(&malo).is_err(), "{malo}");
        }
        assert_eq!(a, antes);
        // Los de GPU Swap, con claves de más, se leen igual.
        let v: Ajustes = serde_json::from_str(r#"{ "idioma": "en", "presupuesto_mib": 11300, "sin_uso_s": 600.0 }"#).unwrap();
        assert_eq!(v.presupuesto_mib, 11300);
    }

    #[test]
    fn tamanos_pico_por_carga() {
        let d = tempfile::tempdir().unwrap();
        let f = d.path().join("m.json");
        let mut t = Tamanos::abrir(&f);
        let m = |x: u32| BTreeMap::from([("qwen4".to_string(), x)]);
        for x in [300, 8694, 8500] {
            t.observar(&m(x));
        }
        assert_eq!(t.mib("qwen4"), Some(8694)); // durante la carga, ya cuenta
        t.observar(&BTreeMap::new());
        assert!(t.actual.is_empty());
        t.observar(&m(100)); // restos: no es una carga
        t.observar(&BTreeMap::new());
        assert_eq!(t.picos["qwen4"], [8694]);
        for v in [8000, 8100, 8200, 8300, 8400] {
            t.observar(&m(v));
            t.observar(&BTreeMap::new());
        }
        assert_eq!(t.picos["qwen4"], [8000, 8100, 8200, 8300, 8400]);
        assert_eq!(Tamanos::abrir(&f).mib("qwen4"), Some(8400));
        t.olvidar("qwen4");
        assert_eq!(Tamanos::abrir(&f).mib("qwen4"), None);
    }

    #[test]
    fn historial_en_disco() {
        let d = tempfile::tempdir().unwrap();
        let f = d.path().join("h.jsonl");
        let mut h = Historial::default();
        h.abrir(&f);
        for i in 0..4500 {
            h.apuntar(json!({ "t": i, "evento": "pide" }));
        }
        assert!(std::fs::read_to_string(&f).unwrap().lines().count() <= 2 * HISTORIAL + 1);
        let mut h = Historial::default();
        h.abrir(&f);
        assert_eq!((h.ultimos(2)[0]["evento"].as_str(), h.ultimos(2)[1]["t"].as_i64()), (Some("arranque"), Some(4499)));
    }
}
