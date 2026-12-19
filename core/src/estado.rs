//! Si un programa está encendido: sus puertos que responden y sus procesos, con desde cuándo y lo que usan de CPU,
//! memoria y gráfica. También la CPU y la RAM de todo el PC.

use std::collections::{HashMap, HashSet};

use serde::Serialize;
use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};

use crate::grafica::{Contadores, UsoGpu};
use crate::manifiesto::{Proceso, Programa};
use crate::rutas::Raiz;

#[derive(Debug, Clone, Default, Serialize)]
pub struct Estado {
    pub encendido: bool,
    /// Los puertos del manifiesto que responden ahora.
    pub puertos: Vec<u16>,
    pub procesos: Vec<Pid>,
    /// Desde cuándo (segundos Unix): el proceso más antiguo.
    pub desde: Option<u64>,
    /// Memoria de todos sus procesos, en MB.
    pub memoria_mb: u64,
    /// CPU de todos sus procesos desde la foto anterior, en % de toda la CPU (como el Administrador de tareas).
    pub cpu: f32,
    /// VRAM dedicada de todos sus procesos, en MB.
    pub vram_mb: u64,
    /// Uso de la gráfica de todos sus procesos, en %.
    pub gpu: f32,
}

#[derive(Debug, Clone, Serialize)]
pub struct Pid {
    pub pid: u32,
    /// El nombre del ejecutable (`python.exe`).
    pub nombre: String,
    /// Su ruta completa, si Windows la da.
    pub exe: String,
    pub memoria_mb: u64,
    pub cpu: f32,
    pub vram_mb: u64,
    pub gpu: f32,
}

/// Un programa que no es de K-Lab.
#[derive(Debug, Clone, Serialize)]
pub struct Otro {
    pub nombre: String,
    pub windows: bool,
    /// MB.
    pub vram: u64,
    pub ram: u64,
    pub cpu: f32,
    pub gpu: f32,
}

/// De Windows, aunque no deje ver su ruta.
const PROTEGIDOS: &[&str] = &[
    "dwm.exe", "csrss.exe", "smss.exe", "wininit.exe", "winlogon.exe", "services.exe", "lsass.exe", "svchost.exe", "fontdrvhost.exe", "msmpeng.exe", "nissrv.exe", "mpdefendercoreservice.exe",
    "securityhealthservice.exe", "audiodg.exe", "lsaiso.exe", "vmmem.exe", "vmmemwsl.exe", "sgrmbroker.exe", "wudfhost.exe", "spoolsv.exe",
];

/// Un programa abierto, para elegirlo de una lista.
#[derive(Debug, Clone, Serialize)]
pub struct Abierto {
    /// En minúsculas (`juego.exe`).
    pub exe: String,
    pub nombre: String,
    /// MB.
    pub vram: u64,
}

/// La CPU y la memoria de todo el PC.
#[derive(Debug, Clone, Default, Serialize)]
pub struct Sistema {
    pub cpu_nombre: String,
    pub nucleos: usize,
    /// Uso de toda la CPU, en %.
    pub cpu: f32,
    /// El mismo, sin los picos de un momento: lo que se enseña como cifra.
    pub cpu_suave: f32,
    pub ram_usada_mb: u64,
    pub ram_total_mb: u64,
    pub swap_usada_mb: u64,
    pub swap_total_mb: u64,
    /// Lo que usan de la gráfica todos los procesos juntos (lo medido por proceso).
    pub vram_procesos_mb: u64,
}

/// Una foto de los procesos de Windows, para mirar todos los programas de una vez.
pub struct Sondeo {
    sys: System,
    /// Los puertos TCP en escucha en la última foto.
    puertos: HashSet<u16>,
    gpu: Option<Contadores>,
    /// Lo que usa de la gráfica cada PID en la última foto.
    uso_gpu: HashMap<u32, UsoGpu>,
    cpu_nombre: String,
    cuando: Option<std::time::Instant>,
    cpu_suave: f32,
}

impl Default for Sondeo {
    fn default() -> Self {
        Self::new()
    }
}

impl Sondeo {
    pub fn new() -> Self {
        let mut sys = System::new().expect("sysinfo funciona en Windows");
        sys.refresh_cpu_all();
        let cpu_nombre = sys.cpus().first().map(|c| c.brand().trim().to_string()).unwrap_or_default();
        let mut s = Sondeo { sys, puertos: HashSet::new(), gpu: Contadores::abrir(), uso_gpu: HashMap::new(), cpu_nombre, cuando: None, cpu_suave: 0.0 };
        s.refrescar();
        s
    }

    /// Vuelve a mirar, si la última vez no fue ahora mismo: el uso de CPU y de la gráfica se mide entre dos fotos, y con
    /// dos muy seguidas sale cualquier cosa.
    pub fn refrescar(&mut self) {
        if self.cuando.is_none_or(|c| c.elapsed() > std::time::Duration::from_millis(700)) {
            self.refrescar_ya();
        }
    }

    pub fn refrescar_ya(&mut self) {
        let pasado = self.cuando.map(|c| c.elapsed().as_secs_f32());
        self.cuando = Some(std::time::Instant::now());
        let que = ProcessRefreshKind::nothing().with_cmd(UpdateKind::Always).with_exe(UpdateKind::OnlyIfNotSet).with_memory().with_cpu();
        self.sys.refresh_processes_specifics(ProcessesToUpdate::All, true, que);
        self.sys.refresh_cpu_usage();
        self.cpu_suave = suavizar(self.cpu_suave, self.sys.global_cpu_usage(), pasado);
        self.sys.refresh_memory();
        self.puertos = puertos_en_escucha();
        self.uso_gpu = self.gpu.as_mut().map(Contadores::medir).unwrap_or_default();
    }

    /// Un proceso y todo lo que cuelga de él (el padre tiene que haber arrancado antes: Windows reutiliza los PID).
    pub fn arbol(&self, pid: u32) -> HashSet<u32> {
        let mut out = HashSet::new();
        let Some(raiz) = self.sys.process(sysinfo::Pid::from_u32(pid)) else { return out };
        out.insert(pid);
        let mut pila = vec![raiz];
        while let Some(padre) = pila.pop() {
            for h in self.sys.processes().values().filter(|h| h.parent() == Some(padre.pid()) && h.start_time() >= padre.start_time()) {
                if out.insert(h.pid().as_u32()) {
                    pila.push(h);
                }
            }
        }
        out
    }

    /// Cuándo arrancó un proceso (segundos Unix); `None` si ya no existe.
    pub fn inicio(&self, pid: u32) -> Option<u64> {
        self.sys.process(sysinfo::Pid::from_u32(pid)).map(sysinfo::Process::start_time)
    }

    /// La RAM de un proceso con todo lo que cuelga de él, en MB.
    pub fn ram_arbol(&self, pid: u32) -> u64 {
        self.arbol(pid).iter().filter_map(|p| self.sys.process(sysinfo::Pid::from_u32(*p))).map(|p| p.memory() / 1_048_576).sum()
    }

    pub fn vram(&self, pid: u32) -> u64 {
        self.uso_gpu.get(&pid).map_or(0, |u| u.vram_mb)
    }

    /// Lo que usa de la gráfica un proceso con todo lo que cuelga de él. `None` si Windows no lo mide.
    pub fn uso_gpu(&self, pid: u32) -> Option<UsoGpu> {
        self.gpu.as_ref()?;
        Some(self.arbol(pid).iter().filter_map(|p| self.uso_gpu.get(p)).fold(UsoGpu::default(), |a, u| UsoGpu {
            uso: a.uso + u.uso,
            tres_d: a.tres_d + u.tres_d,
            video: a.video + u.video,
            vram_mb: a.vram_mb + u.vram_mb,
            compartida_mb: a.compartida_mb + u.compartida_mb,
        }))
    }

    pub fn compartida(&self) -> u64 {
        self.uso_gpu.values().map(|u| u.compartida_mb).sum()
    }

    /// Los procesos que no están en `fuera`, juntos por programa: nombre, si es de Windows, y lo que usan.
    pub fn otros(&self, fuera: &HashSet<u32>) -> Vec<Otro> {
        let windir = std::env::var("WINDIR").unwrap_or_else(|_| "C:\\Windows".into()).to_lowercase() + "\\";
        let nucleos = self.sys.cpus().len().max(1) as f32;
        let mut por: HashMap<String, Otro> = HashMap::new();
        for p in self.sys.processes().values().filter(|p| p.pid().as_u32() > 4 && !fuera.contains(&p.pid().as_u32())) {
            let exe = p.exe().map(|e| e.to_string_lossy().into_owned()).unwrap_or_default();
            let windows = exe.is_empty() || exe.to_lowercase().starts_with(&windir);
            let nombre = if windows { "Windows".into() } else { crate::version::descripcion(&exe) };
            let g = self.uso_gpu.get(&p.pid().as_u32()).copied().unwrap_or_default();
            let o = por.entry(nombre.clone()).or_insert(Otro { nombre, windows, vram: 0, ram: 0, cpu: 0.0, gpu: 0.0 });
            (o.vram, o.ram, o.cpu, o.gpu) = (o.vram + g.vram_mb, o.ram + p.memory() / 1_048_576, o.cpu + p.cpu_usage() / nucleos, o.gpu + g.uso);
        }
        let mut v: Vec<Otro> = por.into_values().collect();
        v.sort_by_key(|o| std::cmp::Reverse((o.vram, o.ram)));
        v
    }

    /// Los programas abiertos, uno por ejecutable: antes los que usan la gráfica. Los de Windows, no.
    pub fn abiertos(&self) -> Vec<Abierto> {
        let windir = std::env::var("WINDIR").unwrap_or_else(|_| "C:\\Windows".into()).to_lowercase() + "\\";
        let mut por: HashMap<String, Abierto> = HashMap::new();
        for p in self.sys.processes().values() {
            let ruta = p.exe().map(|e| e.to_string_lossy().into_owned()).unwrap_or_default();
            if ruta.to_lowercase().starts_with(&windir) || p.pid().as_u32() <= 4 {
                continue;
            }
            let exe = p.name().to_string_lossy().to_lowercase();
            if !exe.ends_with(".exe") || (ruta.is_empty() && PROTEGIDOS.contains(&exe.as_str())) {
                continue;
            }
            // De un programa abierto como administrador no se sabe la ruta: queda su nombre.
            let nombre = if ruta.is_empty() { exe.trim_end_matches(".exe").to_string() } else { crate::version::descripcion(&ruta) };
            por.entry(exe.clone()).or_insert(Abierto { exe, nombre, vram: 0 }).vram += self.vram(p.pid().as_u32());
        }
        let mut v: Vec<Abierto> = por.into_values().collect();
        v.sort_by(|a, b| b.vram.cmp(&a.vram).then_with(|| a.nombre.to_lowercase().cmp(&b.nombre.to_lowercase())));
        v
    }

    /// Cómo se llama un proceso, sin el `.exe`.
    pub fn nombre_de(&self, pid: u32) -> Option<String> {
        let n = self.sys.process(sysinfo::Pid::from_u32(pid))?.name().to_string_lossy().into_owned();
        Some(n.strip_suffix(".exe").unwrap_or(&n).to_string())
    }

    pub fn sistema(&self) -> Sistema {
        const MB: u64 = 1024 * 1024;
        let s = &self.sys;
        Sistema {
            cpu_nombre: self.cpu_nombre.clone(),
            nucleos: s.cpus().len(),
            cpu: s.global_cpu_usage(),
            cpu_suave: self.cpu_suave,
            ram_usada_mb: s.used_memory() / MB,
            ram_total_mb: s.total_memory() / MB,
            swap_usada_mb: s.used_swap() / MB,
            swap_total_mb: s.total_swap() / MB,
            vram_procesos_mb: self.uso_gpu.values().map(|u| u.vram_mb).sum(),
        }
    }

    /// El estado de todos los programas a la vez. Un proceso es del programa cuyas reglas coinciden con él; si no
    /// coincide con ninguno, es del programa de su padre (o abuelo...): así cuentan los procesos que lanza cada
    /// programa (los de Python de ACE Music, los de Electron de Echo) sin repartir dos veces los que son de otro (los
    /// `llama-server` que lanza Llama-Swap son de llama.cpp).
    pub fn estados(&self, programas: &[Programa], r: &Raiz) -> Vec<Estado> {
        let reglas: Vec<Vec<(Option<String>, Option<String>)>> = programas
            .iter()
            .map(|p| {
                let carpeta = p.carpeta(r).to_string_lossy().into_owned();
                p.estado
                    .procesos
                    .iter()
                    .map(|Proceso { exe, contiene }| (exe.as_ref().map(|e| e.to_lowercase()), contiene.as_ref().map(|c| r.expandir(&c.replace("{carpeta}", &carpeta)).to_lowercase())))
                    .collect()
            })
            .collect();

        // Primero, los que coinciden con las reglas de algún programa.
        let mut dueno: HashMap<sysinfo::Pid, usize> = HashMap::new();
        for (pid, proc) in self.sys.processes() {
            let nombre = proc.name().to_string_lossy().to_lowercase();
            let mut linea: Option<String> = None;
            let coincide = |rs: &Vec<(Option<String>, Option<String>)>, linea: &mut Option<String>| {
                rs.iter().any(|(exe, contiene)| {
                    if exe.as_ref().is_some_and(|x| *x != nombre) {
                        return false;
                    }
                    match contiene {
                        None => exe.is_some(),
                        Some(c) => linea.get_or_insert_with(|| proc.cmd().iter().map(|a| a.to_string_lossy()).collect::<Vec<_>>().join(" ").to_lowercase()).contains(c.as_str()),
                    }
                })
            };
            if let Some(i) = reglas.iter().position(|rs| coincide(rs, &mut linea)) {
                dueno.insert(*pid, i);
            }
        }
        // Después, los hijos de esos que no son de nadie, subiendo por los padres (el padre tiene que haber
        // arrancado antes: Windows reutiliza los PID).
        let mut hijos: Vec<(sysinfo::Pid, usize)> = Vec::new();
        for (pid, proc) in self.sys.processes() {
            // Las consolas que Windows pone a cada programa de consola no son del programa.
            if dueno.contains_key(pid) || proc.name().eq_ignore_ascii_case("conhost.exe") {
                continue;
            }
            let (mut actual, mut inicio) = (proc, proc.start_time());
            for _ in 0..16 {
                let Some(padre) = actual.parent().and_then(|pp| self.sys.process(pp)) else { break };
                if padre.start_time() > inicio {
                    break;
                }
                if let Some(i) = dueno.get(&padre.pid()) {
                    hijos.push((*pid, *i));
                    break;
                }
                (actual, inicio) = (padre, padre.start_time());
            }
        }
        dueno.extend(hijos);

        let nucleos = self.sys.cpus().len().max(1) as f32;
        let mut out: Vec<Estado> = programas.iter().map(|p| Estado { puertos: p.estado.puertos.iter().copied().filter(|n| self.puertos.contains(n)).collect(), ..Default::default() }).collect();
        for (pid, i) in dueno {
            let Some(proc) = self.sys.process(pid) else { continue };
            let e = &mut out[i];
            let g = self.uso_gpu.get(&pid.as_u32()).copied().unwrap_or_default();
            let x = Pid {
                pid: pid.as_u32(),
                nombre: proc.name().to_string_lossy().into_owned(),
                exe: proc.exe().map_or_else(String::new, |x| x.to_string_lossy().into_owned()),
                memoria_mb: proc.memory() / (1024 * 1024),
                cpu: proc.cpu_usage() / nucleos,
                vram_mb: g.vram_mb,
                gpu: g.uso,
            };
            e.memoria_mb += x.memoria_mb;
            e.cpu += x.cpu;
            e.vram_mb += x.vram_mb;
            e.gpu += x.gpu;
            e.procesos.push(x);
            let t = proc.start_time();
            if t > 0 && e.desde.is_none_or(|d| t < d) {
                e.desde = Some(t);
            }
        }
        for e in &mut out {
            e.procesos.sort_by_key(|x| x.pid);
            e.encendido = !e.puertos.is_empty() || !e.procesos.is_empty();
        }
        out
    }
}

/// La media de los últimos segundos: cada medida pesa lo que ha durado, así que dos muy seguidas no la mueven.
fn suavizar(antes: f32, ahora: f32, pasado_s: Option<f32>) -> f32 {
    const SEGUNDOS: f32 = 6.0;
    match pasado_s {
        None => ahora,
        Some(s) => antes + (ahora - antes) * (1.0 - (-s / SEGUNDOS).exp()),
    }
}

/// Los puertos TCP en escucha en este PC (IPv4 e IPv6), leídos de la tabla de Windows: al momento y sin conectar.
/// (Conectar para probar es lento: en Windows, un puerto cerrado de este mismo PC no responde «no» al momento.)
pub fn puertos_en_escucha() -> HashSet<u16> {
    use windows_sys::Win32::NetworkManagement::IpHelper::{GetTcp6Table, GetTcpTable};
    const LISTEN: u32 = 2;
    let mut out = HashSet::new();
    // IPv4: MIB_TCPTABLE = número de filas y filas de 5 u32 (estado, ip local, puerto local, ip remota, puerto remoto).
    if let Some(t) = tabla(|b, n| unsafe { GetTcpTable(b.cast(), n, 0) }) {
        for fila in t[1..].chunks_exact(5).take(t[0] as usize) {
            if fila[0] == LISTEN {
                out.insert(u16::from_be(fila[2] as u16));
            }
        }
    }
    // IPv6: MIB_TCP6ROW = estado, ip local (16 bytes), ámbito, puerto local, ip remota (16), ámbito, puerto remoto: 13 u32.
    if let Some(t) = tabla(|b, n| unsafe { GetTcp6Table(b.cast(), n, 0) }) {
        for fila in t[1..].chunks_exact(13).take(t[0] as usize) {
            if fila[0] == LISTEN {
                out.insert(u16::from_be(fila[6] as u16));
            }
        }
    }
    out
}

/// Llama a una función de IP Helper que pide su búfer: primero el tamaño, luego los datos (alineados a u32).
pub(crate) fn tabla(llamar: impl Fn(*mut u32, *mut u32) -> u32) -> Option<Vec<u32>> {
    const ERROR_INSUFFICIENT_BUFFER: u32 = 122;
    let mut bytes = 0u32;
    for _ in 0..3 {
        let mut buf = vec![0u32; (bytes as usize).div_ceil(4).max(1)];
        let mut tam = (buf.len() * 4) as u32;
        match llamar(buf.as_mut_ptr(), &mut tam) {
            0 => return Some(buf),
            ERROR_INSUFFICIENT_BUFFER => bytes = tam + 1024,
            _ => return None,
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ve_un_puerto_abierto_y_uno_cerrado() {
        let l = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let abierto = l.local_addr().unwrap().port();
        let l6 = std::net::TcpListener::bind(("::1", 0)).unwrap();
        let abierto6 = l6.local_addr().unwrap().port();
        let hay = puertos_en_escucha();
        assert!(hay.contains(&abierto) && hay.contains(&abierto6));
        drop((l, l6));
        assert!(!puertos_en_escucha().contains(&abierto));
    }

    #[test]
    fn encuentra_este_proceso_por_su_exe() {
        let exe = std::env::current_exe().unwrap();
        let nombre = exe.file_name().unwrap().to_string_lossy().into_owned();
        let p: Programa = toml::from_str(&format!("nombre = \"x\"\ncategoria = \"Texto\"\ncarpeta = 'C:\\'\n[estado]\nprocesos = [{{ exe = \"{nombre}\" }}]")).unwrap();
        let r = Raiz { raiz: "C:\\".into(), repo: "C:\\".into() };
        let e = Sondeo::new().estados(std::slice::from_ref(&p), &r).remove(0);
        assert!(e.encendido);
        assert!(e.procesos.iter().any(|x| x.pid == std::process::id()));
    }
}
