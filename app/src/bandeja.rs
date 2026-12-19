//! El icono de la bandeja: abrir, la pausa de los turnos de la gráfica y salir. Un punto de color dice cómo está la gráfica.

use std::time::Duration;

use tauri::{
    AppHandle, Manager,
    image::Image,
    menu::{Menu, MenuItem, PredefinedMenuItem, Submenu},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
};

use crate::App;

/// Cuánto dura la pausa; 0, hasta reanudar.
const PAUSAS: &[(&str, &str, u32)] = &[("pausa-30", "30 minutos", 30), ("pausa-60", "1 hora", 60), ("pausa-120", "2 horas", 120), ("pausa-0", "Hasta reanudar", 0)];
/// Lo más largo que admite Windows en el texto de un icono.
const CABE: usize = 127;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Punto {
    /// Nada cargado: sin punto.
    Libre,
    /// Hay modelos cargados que nadie usa ahora.
    Cargada,
    Trabajando,
    Pausa,
}

impl Punto {
    fn color(self) -> Option<[u8; 3]> {
        match self {
            Punto::Libre => None,
            Punto::Cargada => Some([0x38, 0xbd, 0xf8]),
            Punto::Trabajando => Some([0x34, 0xd3, 0x99]),
            Punto::Pausa => Some([0xfb, 0xbf, 0x24]),
        }
    }
}

/// Cómo está la gráfica, para el icono y su texto.
#[derive(Clone, Debug, PartialEq)]
struct Estado {
    punto: Punto,
    texto: String,
}

/// `pausa` dice por qué están parados los turnos; `usan` y `cargan`, los nombres; `vram`, usada y total en MB.
fn estado(pausa: Option<&str>, usan: &[String], cargan: &[String], esperan: usize, vram: Option<(u64, u64)>) -> Estado {
    let (punto, que) = match pausa {
        Some(p) => (Punto::Pausa, p.to_string()),
        None if !usan.is_empty() => (Punto::Trabajando, format!("La usa {}", usan.join(", "))),
        None if !cargan.is_empty() => (Punto::Cargada, format!("Cargado, sin usar: {}", cargan.join(", "))),
        None => (Punto::Libre, "Gráfica libre".into()),
    };
    let mut pie = vram.map_or(String::new(), |(u, t)| format!("\nVRAM: {:.1} de {:.0} GB", u as f64 / 1024.0, t as f64 / 1024.0).replace('.', ","));
    if esperan > 0 {
        pie += &format!(" · {esperan} en cola");
    }
    // Si no cabe, se corta la lista de nombres y no el final.
    let hueco = CABE - "K-Lab\n".len() - pie.chars().count();
    let que = if que.chars().count() > hueco { que.chars().take(hueco - 1).chain(['…']).collect() } else { que };
    Estado { punto, texto: format!("K-Lab\n{que}{pie}") }
}

/// El icono con un punto abajo a la derecha, separado del dibujo por un borde transparente.
fn con_punto(rgba: &[u8], ancho: u32, alto: u32, color: [u8; 3]) -> Vec<u8> {
    let mut v = rgba.to_vec();
    let r = ancho.min(alto) as f32 * 0.23;
    let (cx, cy) = (ancho as f32 - r, alto as f32 - r);
    for (i, px) in v.chunks_exact_mut(4).enumerate() {
        let (x, y) = ((i as u32 % ancho) as f32 + 0.5, (i as u32 / ancho) as f32 + 0.5);
        let d = ((x - cx).powi(2) + (y - cy).powi(2)).sqrt();
        // Lo que cubre de ese píxel cada círculo: así el borde no sale a escalones.
        let (punto, borde) = ((r - d + 0.5).clamp(0.0, 1.0), (r * 1.35 - d + 0.5).clamp(0.0, 1.0));
        let queda = f32::from(px[3]) * (1.0 - borde) / 255.0;
        let alfa = punto + queda * (1.0 - punto);
        if borde > 0.0 && alfa > 0.0 {
            for (c, nuevo) in px.iter_mut().zip(color) {
                *c = ((f32::from(nuevo) * punto + f32::from(*c) * queda * (1.0 - punto)) / alfa).round() as u8;
            }
        }
        px[3] = (alfa * 255.0).round() as u8;
    }
    v
}

fn ahora(st: &App) -> Estado {
    let programas = st.manifiestos();
    let nombre = |id: &str| programas.iter().find(|p| p.id == id).map_or_else(|| if id == "k-lab" { "K-Lab".into() } else { id.to_string() }, |p| p.nombre.clone());
    let v = st.reparto.estado().unwrap_or_default();
    let lista = |k: &str| v[k].as_array().cloned().unwrap_or_default();
    let mut usan: Vec<String> = lista("activos").iter().filter_map(|t| t["cliente"].as_str()).map(nombre).collect();
    // Lo cargado por turnos, por su recurso: un modelo no tiene un programa con su nombre.
    let mut cargan: Vec<String> = lista("cargados").iter().filter_map(|c| c["recurso"].as_str()).map(|r| if r == "voz" { nombre("libra") } else { programas.iter().find(|p| p.gpu == [r]).map_or(r.to_string(), |p| p.nombre.clone()) }).collect();
    for (id, usando) in st.huecos.ocupan() {
        if usando { usan.push(nombre(&id)) } else { cargan.push(nombre(&id)) }
    }
    for l in [&mut usan, &mut cargan] {
        l.sort();
        l.dedup();
    }
    let pausa = match v["bloqueo"].as_str() {
        Some("juego") => Some("Turnos en pausa: hay un juego"),
        Some(_) => Some("Turnos en pausa"),
        None => None,
    };
    let vram = v["vram_mib"].as_u64().zip(v["vram_total_mib"].as_u64());
    estado(pausa, &usan, &cargan, lista("cola").len(), vram)
}

pub fn poner(app: &AppHandle) -> tauri::Result<()> {
    let abrir = MenuItem::with_id(app, "abrir", "Abrir K-Lab", true, None::<&str>)?;
    let pausar = Submenu::new(app, "Pausar los turnos", true)?;
    for (id, texto, _) in PAUSAS {
        pausar.append(&MenuItem::with_id(app, *id, *texto, true, None::<&str>)?)?;
    }
    let reanudar = MenuItem::with_id(app, "reanudar", "Reanudar los turnos", false, None::<&str>)?;
    let liberar = MenuItem::with_id(app, "liberar", "Liberar la gráfica", true, None::<&str>)?;
    let salir = MenuItem::with_id(app, "salir", "Salir", true, None::<&str>)?;
    let raya = || PredefinedMenuItem::separator(app);
    let base = app.default_window_icon().expect("falta el icono").clone().to_owned();
    let icono = TrayIconBuilder::new()
        .icon(base.clone())
        .tooltip("K-Lab")
        .menu(&Menu::with_items(app, &[&abrir, &raya()?, &pausar, &reanudar, &liberar, &raya()?, &salir])?)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, e| match e.id.as_ref() {
            "abrir" => crate::mostrar(app),
            "salir" => app.exit(0),
            "liberar" => crate::liberar(app),
            "reanudar" => app.state::<App>().reparto.con(|a| a.reanudar()),
            id => {
                if let Some((_, _, min)) = PAUSAS.iter().find(|p| p.0 == id) {
                    app.state::<App>().reparto.con(|a| a.pausar(Some(f64::from(*min))));
                }
            }
        })
        .on_tray_icon_event(|tray, e| {
            if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = e {
                crate::mostrar(tray.app_handle());
            }
        })
        .build(app)?;
    // El menú, el punto y el texto del icono, al día.
    let app = app.clone();
    std::thread::spawn(move || {
        let (mut turnos, mut antes) = (None, None::<Estado>);
        loop {
            let st = app.state::<App>();
            let t = (st.reparto.activo(), st.reparto.con_leer(|a| a.bloqueo.pausa));
            if turnos.replace(t) != Some(t) {
                let _ = pausar.set_enabled(t.0 && !t.1);
                let _ = reanudar.set_enabled(t.0 && t.1);
                let _ = liberar.set_enabled(t.0);
            }
            let e = ahora(&st);
            if antes.as_ref().map(|a| a.punto) != Some(e.punto) {
                let dibujo = e.punto.color().map_or_else(|| base.clone(), |c| Image::new_owned(con_punto(base.rgba(), base.width(), base.height(), c), base.width(), base.height()));
                let _ = icono.set_icon(Some(dibujo));
            }
            if antes.as_ref().map(|a| &a.texto) != Some(&e.texto) {
                let _ = icono.set_tooltip(Some(&e.texto));
            }
            antes = Some(e);
            std::thread::sleep(Duration::from_secs(1));
        }
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn el_estado_del_icono() {
        let n = |l: &[&str]| l.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let e = estado(None, &[], &[], 0, Some((1331, 12282)));
        assert_eq!((e.punto, e.texto.as_str()), (Punto::Libre, "K-Lab\nGráfica libre\nVRAM: 1,3 de 12 GB"));
        assert_eq!(estado(None, &[], &n(&["Libra"]), 0, None).punto, Punto::Cargada);
        let e = estado(None, &n(&["Echo"]), &n(&["Libra"]), 2, Some((9000, 12282)));
        assert_eq!((e.punto, e.texto.as_str()), (Punto::Trabajando, "K-Lab\nLa usa Echo\nVRAM: 8,8 de 12 GB · 2 en cola"));
        assert_eq!(estado(Some("Turnos en pausa"), &n(&["Echo"]), &[], 0, None).punto, Punto::Pausa);
        let larga = estado(None, &n(&["Un programa con un nombre largo"; 8]), &[], 3, Some((9000, 12282)));
        assert!(larga.texto.chars().count() <= CABE && larga.texto.ends_with("3 en cola"));
    }

    #[test]
    fn el_punto_solo_toca_su_esquina() {
        let v = con_punto(&[10, 20, 30, 255].repeat(32 * 32), 32, 32, [0, 255, 0]);
        let px = |x: usize, y: usize| &v[(y * 32 + x) * 4..][..4];
        assert_eq!((px(0, 0), px(24, 24)), (&[10, 20, 30, 255][..], &[0, 255, 0, 255][..]));
        // El borde que lo separa.
        assert_eq!(px(15, 24)[3], 0);
        if let Some(d) = std::env::var_os("KLAB_VER_ICONO") {
            std::fs::write(d, &v).unwrap();
        }
    }
}
