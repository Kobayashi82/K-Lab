//! Si un programa está encendido: sus puertos que responden y sus procesos, con desde cuándo y cuánta memoria usan.

use std::net::{Ipv4Addr, SocketAddr, TcpStream};
use std::time::Duration;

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
}

#[derive(Debug, Clone, Serialize)]
pub struct Pid {
    pub pid: u32,
    pub exe: String,
}

/// Una foto de los procesos de Windows, para mirar todos los programas de una vez.
pub struct Sondeo {
    sys: System,
}

impl Default for Sondeo {
    fn default() -> Self {
        Self::new()
    }
}

impl Sondeo {
    pub fn new() -> Self {
        let mut s = Sondeo { sys: System::new().expect("sysinfo funciona en Windows") };
        s.refrescar();
        s
    }

    pub fn refrescar(&mut self) {
        let que = ProcessRefreshKind::nothing().with_cmd(UpdateKind::Always).with_exe(UpdateKind::OnlyIfNotSet).with_memory();
        self.sys.refresh_processes_specifics(ProcessesToUpdate::All, true, que);
    }

    pub fn estado(&self, p: &Programa, r: &Raiz) -> Estado {
        let carpeta = p.carpeta(r).to_string_lossy().into_owned();
        let reglas: Vec<(Option<String>, Option<String>)> = p
            .estado
            .procesos
            .iter()
            .map(|Proceso { exe, contiene }| (exe.as_ref().map(|e| e.to_lowercase()), contiene.as_ref().map(|c| r.expandir(&c.replace("{carpeta}", &carpeta)).to_lowercase())))
            .collect();
        let mut e = Estado { puertos: p.estado.puertos.iter().copied().filter(|&n| escucha(n)).collect(), ..Default::default() };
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

/// Algo escucha en ese puerto de este PC.
pub fn escucha(puerto: u16) -> bool {
    TcpStream::connect_timeout(&SocketAddr::from((Ipv4Addr::LOCALHOST, puerto)), Duration::from_millis(300)).is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ve_un_puerto_abierto_y_uno_cerrado() {
        let l = std::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let abierto = l.local_addr().unwrap().port();
        assert!(escucha(abierto));
        drop(l);
        assert!(!escucha(abierto));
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
