// En release, sin consola.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod acciones;
mod web;

use std::sync::{Mutex, RwLock};

use klab_core::{
    Programa, Raiz,
    entorno::{self, Comprobacion},
    estado::{Estado, Sondeo},
    manifiesto,
};
use serde::Serialize;
use tauri::{
    AppHandle, Manager, RunEvent, WebviewUrl, WebviewWindowBuilder, WindowEvent,
    menu::{Menu, MenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
};
use tauri_plugin_autostart::ManagerExt;

/// Las mismas en todas las ventanas, o WebView2 no las deja convivir (como en K-Fitness).
const BROWSER_ARGS: &str = "--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection";
/// Arranque con Windows: sin abrir la ventana.
const OCULTO: &str = "--oculto";

pub struct App {
    pub raiz: Raiz,
    programas: RwLock<Vec<Programa>>,
    errores: RwLock<Vec<String>>,
    sondeo: Mutex<Sondeo>,
    entorno: Mutex<Vec<Comprobacion>>,
}

/// Lo que enseña la interfaz: cada programa con su estado y sus avisos, y cómo está el entorno.
#[derive(Serialize)]
pub struct Foto {
    raiz: String,
    categorias: &'static [&'static str],
    programas: Vec<Ficha>,
    errores: Vec<String>,
    entorno: Vec<Comprobacion>,
}

#[derive(Serialize)]
struct Ficha {
    #[serde(flatten)]
    programa: Programa,
    /// La carpeta ya expandida.
    ruta: String,
    estado: Estado,
    avisos: Vec<String>,
}

impl App {
    fn cargar(&self) {
        let (p, e) = manifiesto::cargar(&self.raiz);
        *self.programas.write().unwrap() = p;
        *self.errores.write().unwrap() = e;
    }

    pub fn programa(&self, id: &str) -> Option<Programa> {
        self.programas.read().unwrap().iter().find(|p| p.id == id).cloned()
    }

    pub fn foto(&self) -> Foto {
        let mut s = self.sondeo.lock().unwrap();
        s.refrescar();
        let programas = self
            .programas
            .read()
            .unwrap()
            .iter()
            .map(|p| Ficha { programa: p.clone(), ruta: p.carpeta(&self.raiz).display().to_string(), estado: s.estado(p, &self.raiz), avisos: p.avisos(&self.raiz) })
            .collect();
        Foto { raiz: self.raiz.raiz.display().to_string(), categorias: klab_core::CATEGORIAS, programas, errores: self.errores.read().unwrap().clone(), entorno: self.entorno.lock().unwrap().clone() }
    }

    fn revisar_entorno(&self, arreglar: bool) -> Vec<Comprobacion> {
        let r = entorno::revisar(&self.raiz, arreglar).unwrap_or_else(|e| {
            vec![Comprobacion { grupo: "Entorno", que: "entorno.json".into(), resultado: entorno::Resultado::Mal, detalle: format!("{e:#}"), motivo: String::new() }]
        });
        *self.entorno.lock().unwrap() = r.clone();
        r
    }
}

type Cmd<T> = Result<T, String>;

fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}

#[tauri::command]
async fn foto(handle: AppHandle) -> Cmd<Foto> {
    tauri::async_runtime::spawn_blocking(move || handle.state::<App>().foto()).await.map_err(err)
}

/// Arranca (con la variante `indice`), cierra o actualiza un programa con su propio lanzador.
#[tauri::command]
fn accion(handle: AppHandle, id: String, que: String, indice: Option<usize>) -> Cmd<()> {
    let app = handle.state::<App>();
    let p = app.programa(&id).ok_or("no existe ese programa")?;
    let a = match que.as_str() {
        "arrancar" => p.arrancar.get(indice.unwrap_or(0)).cloned(),
        "cerrar" => p.cerrar.clone(),
        "actualizar" => p.actualizar.clone(),
        _ => None,
    }
    .ok_or("ese programa no tiene esa acción")?;
    acciones::lanzar(&p.carpeta(&app.raiz), &a, que == "actualizar").map_err(|e| format!("{e:#}"))
}

/// Abre su web en el navegador o su carpeta en el Explorador.
#[tauri::command]
fn abrir(handle: AppHandle, id: String, que: String) -> Cmd<()> {
    let app = handle.state::<App>();
    let p = app.programa(&id).ok_or("no existe ese programa")?;
    let destino = match que.as_str() {
        "web" => p.web.clone().ok_or("no tiene web")?,
        "carpeta" => p.carpeta(&app.raiz).display().to_string(),
        _ => return Err("¿abrir qué?".into()),
    };
    acciones::abrir(&destino).map_err(|e| format!("{e:#}"))
}

#[tauri::command]
async fn entorno(handle: AppHandle, arreglar: bool) -> Cmd<Vec<Comprobacion>> {
    tauri::async_runtime::spawn_blocking(move || handle.state::<App>().revisar_entorno(arreglar)).await.map_err(err)
}

/// Vuelve a leer los manifiestos (después de editarlos).
#[tauri::command]
fn recargar(handle: AppHandle) {
    handle.state::<App>().cargar();
}

#[tauri::command]
fn get_autostart(handle: AppHandle) -> Cmd<bool> {
    handle.autolaunch().is_enabled().map_err(err)
}

#[tauri::command]
fn set_autostart(handle: AppHandle, on: bool) -> Cmd<()> {
    if copia_de_pruebas() {
        return Err("es una copia de pruebas: no cambia el arranque con Windows".into());
    }
    let a = handle.autolaunch();
    if on { a.enable() } else { a.disable() }.map_err(err)
}

/// Una copia de pruebas (`KLAB_PORT` puesto) no toca el arranque con Windows ni se queda como única instancia.
fn copia_de_pruebas() -> bool {
    std::env::var_os("KLAB_PORT").is_some()
}

fn mostrar(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.unminimize();
        let _ = w.show();
        let _ = w.set_focus();
        return;
    }
    let w = WebviewWindowBuilder::new(app, "main", WebviewUrl::App("index.html".into()))
        .title("K-Lab")
        .inner_size(1280.0, 860.0)
        .min_inner_size(720.0, 520.0)
        .additional_browser_args(BROWSER_ARGS)
        .background_color(tauri::window::Color(17, 19, 24, 255))
        .center()
        .build();
    if let Err(e) = w {
        eprintln!("no se pudo abrir la ventana: {e}");
    }
}

fn main() {
    let exe = std::env::current_exe().expect("¿dónde está el exe?");
    let Some(raiz) = Raiz::buscar(exe.parent().unwrap_or(&exe)).or_else(|| Raiz::buscar(&std::env::current_dir().unwrap_or_default())) else {
        eprintln!("K-Lab no encuentra su repo (entorno.json y programas) junto al exe ni en la carpeta actual; KLAB_REPO lo fija");
        std::process::exit(1);
    };
    let mut builder = tauri::Builder::default();
    if !copia_de_pruebas() {
        builder = builder.plugin(tauri_plugin_single_instance::init(|app, _, _| mostrar(app)));
    }
    builder
        .plugin(tauri_plugin_autostart::init(tauri_plugin_autostart::MacosLauncher::LaunchAgent, Some(vec![OCULTO])))
        .setup(move |app| {
            let st = App { raiz, programas: Default::default(), errores: Default::default(), sondeo: Mutex::new(Sondeo::new()), entorno: Default::default() };
            st.cargar();
            app.manage(st);
            // Al arrancar se revisa el entorno y se rehace lo que falte (una copia de pruebas solo lo mira).
            let handle = app.handle().clone();
            std::thread::spawn(move || {
                let r = handle.state::<App>().revisar_entorno(!copia_de_pruebas());
                for c in r.iter().filter(|c| c.resultado != entorno::Resultado::Bien) {
                    eprintln!("entorno: {:?} {} {}", c.resultado, c.que, c.detalle);
                }
            });
            tauri::async_runtime::spawn(web::servir(app.handle().clone()));
            if copia_de_pruebas() {
                mostrar(app.handle());
                return Ok(());
            }

            let abrir = MenuItem::with_id(app, "abrir", "Abrir K-Lab", true, None::<&str>)?;
            let salir = MenuItem::with_id(app, "salir", "Salir", true, None::<&str>)?;
            TrayIconBuilder::new()
                .icon(app.default_window_icon().expect("falta el icono").clone())
                .tooltip("K-Lab")
                .menu(&Menu::with_items(app, &[&abrir, &salir])?)
                .show_menu_on_left_click(false)
                .on_menu_event(|app, e| match e.id.as_ref() {
                    "abrir" => mostrar(app),
                    "salir" => app.exit(0),
                    _ => {}
                })
                .on_tray_icon_event(|tray, e| {
                    if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = e {
                        mostrar(tray.app_handle());
                    }
                })
                .build(app)?;

            // Si arranca con Windows, que sea este exe, esté donde esté. Si se quitó, no se vuelve a poner.
            let auto = app.autolaunch();
            if auto.is_enabled().unwrap_or(false) {
                auto.enable().inspect_err(|e| eprintln!("arranque con Windows: {e:#}")).ok();
            }
            if !std::env::args().any(|a| a == OCULTO) {
                mostrar(app.handle());
            }
            Ok(())
        })
        // Cerrar la ventana la esconde: el programa sigue en la bandeja.
        .on_window_event(|w, e| {
            if let WindowEvent::CloseRequested { api, .. } = e
                && w.label() == "main"
                && !copia_de_pruebas()
            {
                api.prevent_close();
                let _ = w.hide();
            }
        })
        .invoke_handler(tauri::generate_handler![foto, accion, abrir, entorno, recargar, get_autostart, set_autostart])
        .build(tauri::generate_context!())
        .expect("error al arrancar K-Lab")
        .run(|_, e| {
            // Sin ventanas sigue en la bandeja: solo se sale con «Salir», que trae un código.
            if let RunEvent::ExitRequested { code: None, api, .. } = e
                && !copia_de_pruebas()
            {
                api.prevent_exit();
            }
        });
}
