//! Si un programa está encendido: sus puertos que responden y sus procesos, con desde cuándo y cuánta memoria usan.

use std::collections::HashSet;

use serde::Serialize;
use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};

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
    /// CPU de todos sus procesos desde la foto anterior, en % de un núcleo (puede pasar de 100).
    pub cpu: f32,
}

#[derive(Debug, Clone, Serialize)]
pub struct Pid {
    pub pid: u32,
    pub exe: String,
}

/// Una foto de los procesos de Windows, para mirar todos los programas de una vez.
pub struct Sondeo {
    sys: System,
    /// Los puertos TCP en escucha en la última foto.
    puertos: HashSet<u16>,
}

impl Default for Sondeo {
    fn default() -> Self {
        Self::new()
    }
}

impl Sondeo {
    pub fn new() -> Self {
        let mut s = Sondeo { sys: System::new().expect("sysinfo funciona en Windows"), puertos: HashSet::new() };
        s.refrescar();
        s
    }

    pub fn refrescar(&mut self) {
        let que = ProcessRefreshKind::nothing().with_cmd(UpdateKind::Always).with_exe(UpdateKind::OnlyIfNotSet).with_memory().with_cpu();
        self.sys.refresh_processes_specifics(ProcessesToUpdate::All, true, que);
        self.puertos = puertos_en_escucha();
    }

    pub fn estado(&self, p: &Programa, r: &Raiz) -> Estado {
        let carpeta = p.carpeta(r).to_string_lossy().into_owned();
        let reglas: Vec<(Option<String>, Option<String>)> = p
            .estado
            .procesos
            .iter()
            .map(|Proceso { exe, contiene }| (exe.as_ref().map(|e| e.to_lowercase()), contiene.as_ref().map(|c| r.expandir(&c.replace("{carpeta}", &carpeta)).to_lowercase())))
            .collect();
        let mut e = Estado { puertos: p.estado.puertos.iter().copied().filter(|n| self.puertos.contains(n)).collect(), ..Default::default() };
        if !reglas.is_empty() {
            for (pid, proc) in self.sys.processes() {
                let nombre = proc.name().to_string_lossy().to_lowercase();
                let mut linea: Option<String> = None;
                let coincide = reglas.iter().any(|(exe, contiene)| {
                    if exe.as_ref().is_some_and(|x| *x != nombre) {
                        return false;
                    }
                    match contiene {
                        None => exe.is_some(),
                        Some(c) => linea
                            .get_or_insert_with(|| proc.cmd().iter().map(|a| a.to_string_lossy()).collect::<Vec<_>>().join(" ").to_lowercase())
                            .contains(c.as_str()),
                    }
                });
                if coincide {
                    e.procesos.push(Pid { pid: pid.as_u32(), exe: proc.exe().map_or_else(|| nombre.clone(), |x| x.to_string_lossy().into_owned()) });
                    e.memoria_mb += proc.memory() / (1024 * 1024);
                    e.cpu += proc.cpu_usage();
                    let t = proc.start_time();
                    if t > 0 && e.desde.is_none_or(|d| t < d) {
                        e.desde = Some(t);
                    }
                }
            }
        }
        e.procesos.sort_by_key(|x| x.pid);
        e.encendido = !e.puertos.is_empty() || !e.procesos.is_empty();
        e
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
fn tabla(llamar: impl Fn(*mut u32, *mut u32) -> u32) -> Option<Vec<u32>> {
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
        let e = Sondeo::new().estado(&p, &r);
        assert!(e.encendido);
        assert!(e.procesos.iter().any(|x| x.pid == std::process::id()));
    }
}
