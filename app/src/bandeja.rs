//! El icono de la bandeja: abrir, la pausa de los turnos de la gráfica y salir.

use std::time::Duration;

use tauri::{
    AppHandle, Manager,
    menu::{Menu, MenuItem, PredefinedMenuItem, Submenu},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
};

use crate::App;

/// Cuánto dura la pausa; 0, hasta reanudar.
const PAUSAS: &[(&str, &str, u32)] = &[("pausa-30", "30 minutos", 30), ("pausa-60", "1 hora", 60), ("pausa-120", "2 horas", 120), ("pausa-0", "Hasta reanudar", 0)];

pub fn poner(app: &AppHandle) -> tauri::Result<()> {
    let abrir = MenuItem::with_id(app, "abrir", "Abrir K-Lab", true, None::<&str>)?;
    let pausar = Submenu::new(app, "Pausar los turnos", true)?;
    for (id, texto, _) in PAUSAS {
        pausar.append(&MenuItem::with_id(app, *id, *texto, true, None::<&str>)?)?;
    }
    let reanudar = MenuItem::with_id(app, "reanudar", "Reanudar los turnos", false, None::<&str>)?;
    let salir = MenuItem::with_id(app, "salir", "Salir", true, None::<&str>)?;
    let raya = || PredefinedMenuItem::separator(app);
    let icono = TrayIconBuilder::new()
        .icon(app.default_window_icon().expect("falta el icono").clone())
        .tooltip("K-Lab")
        .menu(&Menu::with_items(app, &[&abrir, &raya()?, &pausar, &reanudar, &raya()?, &salir])?)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, e| match e.id.as_ref() {
            "abrir" => crate::mostrar(app),
            "salir" => app.exit(0),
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
    // El menú y el texto del icono dicen cómo están los turnos.
    let app = app.clone();
    std::thread::spawn(move || {
        let mut antes = None;
        loop {
            let st = app.state::<App>();
            let ahora = (st.reparto.activo(), st.reparto.con_leer(|a| (a.bloqueo.pausa, a.bloqueo.juego)));
            if antes != Some(ahora) {
                antes = Some(ahora);
                let (activo, (pausa, juego)) = ahora;
                let _ = pausar.set_enabled(activo && !pausa);
                let _ = reanudar.set_enabled(activo && pausa);
                let _ = icono.set_tooltip(Some(if pausa { "K-Lab: turnos en pausa" } else if juego { "K-Lab: turnos en pausa (juego)" } else { "K-Lab" }));
            }
            std::thread::sleep(Duration::from_secs(1));
        }
    });
    Ok(())
}
