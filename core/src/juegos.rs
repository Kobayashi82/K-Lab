//! Si hay un juego, y si hay alguien delante del PC.
//!
//! Juego: la ventana de delante ocupa su monitor entero (o Windows dice que hay una aplicación 3D a pantalla completa) y
//! su programa no está en la lista de los que no lo son. También los de `juegos_siempre`, aunque vayan en ventana.
//!
//! Y tiene que usar la gráfica de verdad (VRAM o 3D): uno que apenas la usa no estorba, ni tampoco un vídeo. Los de
//! `juegos_siempre` cuentan sin mirarlo.
//!
//! El bloqueo empieza tras unos segundos seguidos y dura mientras el juego siga abierto y usándola, aunque se pase a
//! otra ventana; acaba un rato después de cerrarlo o de que la suelte. Los de `juegos_solo_delante` solo bloquean mientras están delante.

use std::collections::BTreeMap;

use crate::grafica::UsoGpu;
use crate::turnos::{Ajustes, Arbitro};

/// `SHQueryUserNotificationState`: una aplicación Direct3D a pantalla completa.
const D3D_COMPLETA: i32 = 3;

/// De Windows: pueden ocupar la pantalla, pero siempre están abiertos. No se espera a que se cierren.
const DE_WINDOWS: &[&str] = &[
    "lockapp.exe", "logonui.exe", "searchhost.exe", "shellexperiencehost.exe", "startmenuexperiencehost.exe", "textinputhost.exe", "gamebar.exe", "explorer.exe", "applicationframehost.exe",
];

/// La ventana de delante.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Delante {
    /// En minúsculas (`game.exe`); vacío si no se sabe.
    pub exe: String,
    pub completa: bool,
    pub aviso: i32,
    pub pid: u32,
}

fn es_juego(d: &Delante, aj: &Ajustes) -> bool {
    aj.juegos_siempre.contains(&d.exe) || (!aj.juegos_excluir.contains(&d.exe) && (d.completa || d.aviso == D3D_COMPLETA))
}

/// Si usa la gráfica como un juego. Sin medida, se da por hecho. Con vídeo descomprimiéndose, el 3D no dice nada: solo
/// lo está pintando.
fn la_usa(u: Option<UsoGpu>, aj: &Ajustes) -> bool {
    u.is_none_or(|u| u.vram_mb >= u64::from(aj.juego_vram_mib) || (u.tres_d >= aj.juego_uso as f32 && u.video < 1.0))
}

/// Lo mira cada segundo y se lo dice al árbitro.
#[derive(Default)]
pub struct Vigia {
    /// Los juegos confirmados que siguen abiertos.
    abiertos: BTreeMap<u32, String>,
    /// Desde cuándo hay uno delante (sin confirmar), y desde cuándo no lo hay (con el bloqueo puesto).
    visto: Option<f64>,
    libre: Option<f64>,
    antes: u32,
}

impl Vigia {
    pub fn mirar(&mut self, arb: &mut Arbitro, d: &Delante, ahora: f64, abierto: impl Fn(u32, &str) -> bool, uso: impl Fn(u32) -> Option<UsoGpu>) {
        let aj = arb.aj.clone();
        if !aj.juegos_auto {
            self.abiertos.clear();
            return arb.poner_juego(false, "");
        }
        let siempre = aj.juegos_siempre.contains(&d.exe);
        let no_esperar = |e: &str| {
            let en = |l: &[String]| l.iter().any(|x| x == e);
            (en(&aj.juegos_excluir) && !en(&aj.juegos_siempre)) || en(&aj.juegos_solo_delante) || DE_WINDOWS.contains(&e)
        };
        let usa = |p: u32, e: &str| aj.juegos_siempre.iter().any(|x| x == e) || la_usa(if p == 0 { None } else { uso(p) }, &aj);
        let juego = es_juego(d, &aj) && usa(d.pid, &d.exe);
        if !juego || self.antes != d.pid {
            self.visto = None;
        }
        self.antes = d.pid;
        if juego && ahora - *self.visto.get_or_insert(ahora) >= aj.juego_entrar_s {
            // Sin ventana completa (solo lo dice Windows) puede ser un panel encima del juego: no se apunta.
            if d.pid != 0 && !d.exe.is_empty() && !no_esperar(&d.exe) && (d.completa || siempre) {
                self.abiertos.insert(d.pid, d.exe.clone());
            }
            arb.poner_juego(true, &d.exe);
        }
        self.abiertos.retain(|p, e| !no_esperar(e) && abierto(*p, e));
        if !arb.bloqueo.juego {
            return;
        }
        // Se cerró uno y queda otro.
        if let Some(e) = self.abiertos.iter().find(|(p, e)| usa(**p, e)).map(|x| x.1).filter(|_| !self.abiertos.values().any(|e| *e == arb.bloqueo.juego_exe)) {
            arb.bloqueo.juego_exe = e.clone();
        }
        if juego || self.abiertos.iter().any(|(p, e)| usa(*p, e)) {
            self.libre = None;
        } else if ahora - *self.libre.get_or_insert(ahora) >= aj.juego_salir_s {
            self.libre = None;
            arb.poner_juego(false, "");
        }
    }
}

// ---------- Windows ----------

/// El nombre de un proceso, en minúsculas; vacío si no se sabe o ya ha acabado.
fn exe_de(pid: u32) -> String {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Threading::{GetExitCodeProcess, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW};
    // SAFETY: el identificador se comprueba y se cierra; el búfer va con su longitud.
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if h.is_null() {
            return String::new();
        }
        let (mut fin, mut buf, mut n) = (0u32, [0u16; 1024], 1024u32);
        // Un proceso acabado sigue existiendo mientras otro (Steam) lo tenga cogido: 259 es «en marcha».
        let vivo = GetExitCodeProcess(h, &mut fin) == 0 || fin == 259;
        let bien = vivo && QueryFullProcessImageNameW(h, 0, buf.as_mut_ptr(), &mut n) != 0;
        CloseHandle(h);
        if !bien {
            return String::new();
        }
        String::from_utf16_lossy(&buf[..n as usize]).rsplit('\\').next().unwrap_or_default().to_lowercase()
    }
}

/// Con el nombre: Windows reutiliza los números de proceso.
pub fn sigue_abierto(pid: u32, exe: &str) -> bool {
    exe_de(pid) == exe
}

pub fn delante() -> Delante {
    use windows_sys::Win32::Foundation::RECT;
    use windows_sys::Win32::Graphics::Gdi::{GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow};
    use windows_sys::Win32::UI::Shell::SHQueryUserNotificationState;
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetClassNameW, GetForegroundWindow, GetWindowRect, GetWindowThreadProcessId};
    // SAFETY: consultas sobre la ventana de delante, con estructuras nuestras y sus tamaños.
    unsafe {
        let mut aviso = 0;
        SHQueryUserNotificationState(&mut aviso);
        let v = GetForegroundWindow();
        if v.is_null() {
            return Delante { aviso, ..Default::default() };
        }
        let mut clase = [0u16; 256];
        let n = GetClassNameW(v, clase.as_mut_ptr(), 256).max(0) as usize;
        if ["Progman", "WorkerW", "Shell_TrayWnd", "Shell_SecondaryTrayWnd"].contains(&String::from_utf16_lossy(&clase[..n]).as_str()) {
            return Delante { exe: "explorer.exe".into(), aviso, ..Default::default() };
        }
        let mut r: RECT = std::mem::zeroed();
        let mut m = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..std::mem::zeroed() };
        let mut pid = 0;
        let medida = GetWindowRect(v, &mut r) != 0 && GetMonitorInfoW(MonitorFromWindow(v, MONITOR_DEFAULTTONEAREST), &mut m) != 0;
        GetWindowThreadProcessId(v, &mut pid);
        let p = m.rcMonitor;
        Delante { exe: exe_de(pid), completa: medida && r.left <= p.left && r.top <= p.top && r.right >= p.right && r.bottom >= p.bottom, aviso, pid }
    }
}

/// Lo que hace que nadie toca el ratón ni el teclado.
pub fn inactivo_s() -> f64 {
    use windows_sys::Win32::System::SystemInformation::GetTickCount;
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};
    let mut i = LASTINPUTINFO { cbSize: size_of::<LASTINPUTINFO>() as u32, dwTime: 0 };
    // SAFETY: estructura nuestra con su tamaño.
    if unsafe { GetLastInputInfo(&mut i) } == 0 {
        return 0.0;
    }
    // SAFETY: sin argumentos.
    f64::from(unsafe { GetTickCount() }.wrapping_sub(i.dwTime)) / 1000.0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(exe: &str, completa: bool, aviso: i32, pid: u32) -> Delante {
        Delante { exe: exe.into(), completa, aviso, pid }
    }

    #[test]
    fn que_es_un_juego() {
        let aj = Ajustes { juegos_siempre: vec!["minecraft.exe".into()], ..Default::default() };
        for (d, si) in [
            (v("game.exe", true, 0, 1), true),
            (v("game.exe", false, 5, 1), false),
            (v("game.exe", false, D3D_COMPLETA, 1), true),
            (v("chrome.exe", true, 0, 1), false),
            (v("electron.exe", true, D3D_COMPLETA, 1), false),
            (v("telegram.exe", true, 0, 1), false), // vídeos a pantalla completa: no es un juego (usuario)
            (v("k-fitness.exe", true, 2, 1), false),
            (v("k-movies.exe", true, D3D_COMPLETA, 1), false),
            (v("minecraft.exe", false, 5, 1), true),
        ] {
            assert_eq!(es_juego(&d, &aj), si, "{d:?}");
        }
    }

    #[test]
    fn margenes() {
        let (mut a, mut x) = (Arbitro::new(Ajustes::default(), || 0.0), Vigia::default());
        let (juego, escritorio) = (v("game.exe", true, 3, 0), v("explorer.exe", false, 5, 0));
        for (t, d, bloquea) in [(0., &escritorio, false), (10., &juego, false), (12., &juego, false), (13., &juego, true), (20., &escritorio, true), (25., &juego, true), (30., &escritorio, true), (49., &escritorio, true), (50., &escritorio, false)] {
            x.mirar(&mut a, d, t, |_, _| false, |_| None);
            assert_eq!(a.bloqueo.juego, bloquea, "{t}");
        }
    }

    #[test]
    fn dura_mientras_siga_abierto() {
        let (mut a, mut x) = (Arbitro::new(Ajustes::default(), || 0.0), Vigia::default());
        let escritorio = v("explorer.exe", false, 5, 1);
        let mut mira = |t: f64, d: &Delante, vivos: &[u32]| {
            x.mirar(&mut a, d, t, |p, _| vivos.contains(&p), |_| None);
            (a.bloqueo.juego, a.bloqueo.juego_exe.clone())
        };
        mira(0., &v("game.exe", true, 3, 7), &[7, 8]);
        mira(3., &v("game.exe", true, 3, 7), &[7, 8]);
        assert!(mira(5000., &escritorio, &[7, 8]).0); // en segundo plano, pero abierto
        mira(5001., &v("otro.exe", true, 3, 8), &[7, 8]);
        mira(5004., &v("otro.exe", true, 3, 8), &[7, 8]);
        assert_eq!(mira(5100., &escritorio, &[8]), (true, "otro.exe".into()));
        mira(5200., &escritorio, &[]);
        assert!(mira(5219., &escritorio, &[]).0);
        assert!(!mira(5220., &escritorio, &[]).0);
    }

    #[test]
    fn solo_delante_y_cambios_sobre_la_marcha() {
        let (mut a, mut x) = (Arbitro::new(Ajustes { juegos_solo_delante: vec!["panel.exe".into()], ..Default::default() }, || 0.0), Vigia::default());
        let escritorio = v("explorer.exe", false, 5, 1);
        for (t, exe) in [(0., "panel.exe"), (1000., "visor.exe")] {
            for d in [0., 3.] {
                x.mirar(&mut a, &v(exe, true, 2, 7), t + d, |_, _| true, |_| None);
            }
            assert!(a.bloqueo.juego);
            for d in [10., 30.] {
                x.mirar(&mut a, &escritorio, t + d, |_, _| true, |_| None);
            }
            assert_eq!(a.bloqueo.juego, exe == "visor.exe");
        }
        a.aj.juegos_excluir.push("visor.exe".into());
        for t in [1040., 1060.] {
            x.mirar(&mut a, &escritorio, t, |_, _| true, |_| None);
        }
        assert!(!a.bloqueo.juego);
        a.aj.juegos_auto = false;
        for t in 0..10 {
            x.mirar(&mut a, &v("game.exe", true, 3, 9), 2000. + f64::from(t), |_, _| true, |_| None);
        }
        assert!(!a.bloqueo.juego);
    }

    #[test]
    fn solo_si_usa_la_grafica() {
        let uso = |vram_mb: u64, tres_d: f32, video: f32| Some(UsoGpu { vram_mb, tres_d, video, ..Default::default() });
        let aj = Ajustes::default();
        for (u, si) in [(uso(3000, 0., 0.), true), (uso(300, 80., 0.), true), (uso(300, 5., 0.), false), (uso(600, 45., 20.), false), (None, true)] {
            assert_eq!(la_usa(u, &aj), si, "{u:?}");
        }
        // Uno de cartas a pantalla completa no bloquea; si empieza a usarla, sí; y al soltarla, se acaba.
        let (mut a, mut x) = (Arbitro::new(Ajustes::default(), || 0.0), Vigia::default());
        let juego = v("game.exe", true, 3, 7);
        for (t, vram, bloquea) in [(0., 200, false), (10., 200, false), (11., 4000, false), (14., 4000, true), (20., 200, true), (39., 200, true), (40., 200, false), (60., 200, false)] {
            x.mirar(&mut a, &juego, t, |_, _| true, |_| uso(vram, 3., 0.));
            assert_eq!(a.bloqueo.juego, bloquea, "{t}");
        }
    }

    #[test]
    fn windows_responde() {
        delante();
        assert!(inactivo_s() >= 0.0);
        assert!(!exe_de(std::process::id()).is_empty());
    }
}
