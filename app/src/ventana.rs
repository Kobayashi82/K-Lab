//! La ventana se abre como se dejó: tamaño, sitio y maximizada (como K-Fitness). Se guarda en las preferencias.

use anyhow::Result;
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager, PhysicalPosition, PhysicalSize, WebviewWindow};

use crate::App;

/// En píxeles de la pantalla. El tamaño y el sitio son los de la ventana normal, aunque ahora esté maximizada.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Sitio {
    x: i32,
    y: i32,
    ancho: u32,
    alto: u32,
    maximizada: bool,
}

/// Se llama cada pocos segundos y al esconderla, no solo al salir: así se guarda aunque el programa termine de golpe.
pub fn recordar(app: &AppHandle) -> Result<()> {
    let Some(w) = app.get_webview_window("main") else { return Ok(()) };
    if !w.is_visible()? || w.is_minimized()? {
        return Ok(());
    }
    let datos = &app.state::<App>().datos;
    let antes = datos.preferencias().ventana;
    let mut s = antes.clone().unwrap_or_default();
    s.maximizada = w.is_maximized()?;
    if !s.maximizada {
        let (en, tam) = (w.outer_position()?, w.inner_size()?);
        (s.x, s.y, s.ancho, s.alto) = (en.x, en.y, tam.width, tam.height);
    }
    if antes.as_ref() != Some(&s) {
        datos.cambiar(|p| p.ventana = Some(s))?;
    }
    Ok(())
}

/// Deja la ventana recién creada como estaba. Si ese monitor ya no está, se queda centrada.
pub fn restaurar(app: &AppHandle, w: &WebviewWindow) -> Result<()> {
    let Some(s) = app.state::<App>().datos.preferencias().ventana else { return Ok(()) };
    // Que se vea un buen trozo de la barra de título en algún monitor.
    let se_ve = w.available_monitors()?.iter().any(|m| {
        let a = m.work_area();
        let (izq, arriba) = (a.position.x, a.position.y);
        let (der, abajo) = (izq + a.size.width as i32, arriba + a.size.height as i32);
        (s.x + s.ancho as i32).min(der) - s.x.max(izq) >= 150 && s.y >= arriba - 10 && s.y + 40 <= abajo
    });
    if s.ancho > 0 && se_ve {
        // Dos veces el tamaño: al pasar a un monitor con otra escala, Windows lo cambia.
        w.set_size(PhysicalSize::new(s.ancho, s.alto))?;
        w.set_position(PhysicalPosition::new(s.x, s.y))?;
        w.set_size(PhysicalSize::new(s.ancho, s.alto))?;
    }
    if s.maximizada {
        w.maximize()?;
    }
    Ok(())
}
