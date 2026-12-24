//! La ventana se abre como se dejó: tamaño, sitio y maximizada (como K-Fitness). Se guarda en las preferencias.

use anyhow::Result;
use klab_core::apunta;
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

/// Una ventanita abajo a la derecha, encima de la barra de tareas y de lo demás, con una página de K-Lab (`?consulta`).
pub fn pequena(app: &AppHandle, etiqueta: String, consulta: String, ancho: f64, alto: f64) {
    use tauri::{WebviewUrl, WebviewWindowBuilder};
    if std::env::var_os("KLAB_OCULTO").is_some() {
        return;
    }
    let (a, url) = (app.clone(), format!("http://127.0.0.1:{}/?{consulta}", crate::web::puerto()));
    let _ = app.run_on_main_thread(move || {
        let Ok(url) = url.parse() else { return };
        let v = WebviewWindowBuilder::new(&a, etiqueta, WebviewUrl::External(url))
            .title("K-Lab")
            .additional_browser_args(crate::BROWSER_ARGS)
            .background_color(tauri::window::Color(20, 24, 33, 255))
            .inner_size(ancho, alto)
            .decorations(false)
            .resizable(false)
            .always_on_top(true)
            .skip_taskbar(true)
            .focused(false)
            .visible(false)
            .build();
        let Ok(v) = v.inspect_err(|e| apunta!("no se ha podido enseñar el aviso: {e}")) else { return };
        if let (Ok(Some(m)), Ok(t)) = (v.primary_monitor(), v.outer_size()) {
            let z = m.work_area();
            let _ = v.set_position(PhysicalPosition::new(z.position.x + z.size.width as i32 - t.width as i32 - 16, z.position.y + z.size.height as i32 - t.height as i32 - 16));
        }
        let _ = v.show();
    });
}

/// Lo que sobra del menú del botón derecho de WebView2 en las webs de las pestañas (en K-Lab lo quita entero la interfaz): guardar la página,
/// imprimirla y sus herramientas. Se queda lo útil: copiar, pegar, atrás, recargar...
const SOBRA_EN_EL_MENU: &[&str] = &["saveAs", "print", "createQrCode", "share", "webCapture", "moreTools", "inspectElement", "other"];

pub fn recortar_menu(w: &WebviewWindow) {
    let res = w.with_webview(|wv| {
        use webview2_com::ContextMenuRequestedEventHandler;
        use webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2_11;
        use windows::core::{Interface, PWSTR};
        // SAFETY: llamadas COM sobre el WebView2 de esta ventana, en su hilo (with_webview lo garantiza).
        unsafe {
            let Ok(core) = wv.controller().CoreWebView2() else { return };
            let Ok(core) = core.cast::<ICoreWebView2_11>() else { return };
            let quitar = ContextMenuRequestedEventHandler::create(Box::new(|_, args| {
                let Some(args) = args else { return Ok(()) };
                let items = args.MenuItems()?;
                let mut n = 0u32;
                items.Count(&mut n)?;
                for i in (0..n).rev() {
                    let item = items.GetValueAtIndex(i)?;
                    let mut nombre = PWSTR::null();
                    item.Name(&mut nombre)?;
                    if SOBRA_EN_EL_MENU.contains(&webview2_com::take_pwstr(nombre).as_str()) {
                        items.RemoveValueAtIndex(i)?;
                    }
                }
                Ok(())
            }));
            let mut ficha = 0i64;
            let _ = core.add_ContextMenuRequested(&quitar, &mut ficha);
        }
    });
    if let Err(e) = res {
        apunta!("no se pudo recortar el menú del botón derecho: {e}");
    }
}
