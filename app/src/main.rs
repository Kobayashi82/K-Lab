// En release, sin consola.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod acciones;
mod act_modelos;
mod actualizar;
mod api_gpu;
mod bandeja;
mod casa;
mod comando;
mod cuentas;
mod datos;
mod detalle;
mod gpu;
mod hilos;
mod historia;
mod hueco;
mod llm;
mod noticias;
mod notificar;
mod novedades;
mod ordenes;
mod pasarela;
mod pronta;
mod puerta;
mod reparto;
mod reposo;
mod sandbox;
mod ventana;
mod web;

use std::time::{Duration, Instant};

use hilos::{aguantar, al_salir};
use klab_core::{
    Programa, Raiz, apunta, avisos, diario,
    entorno::{self, Comprobacion},
    estado::{Estado, Sistema, Sondeo},
    guardado,
    manifiesto,
};
use parking_lot::{Mutex, RwLock};
use serde::Serialize;
use serde_json::Value;
use tauri::{
    AppHandle, Manager, RunEvent, WebviewUrl, WebviewWindowBuilder, WindowEvent,
};
use tauri_plugin_autostart::ManagerExt;

/// Las mismas en todas las ventanas, o WebView2 no las deja convivir (como en K-Fitness).
const BROWSER_ARGS: &str = "--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection";
/// El nombre de su registro, como si fuera un programa más.
pub const YO: &str = "k-lab";
/// Arranque con Windows: sin abrir la ventana.
const OCULTO: &str = "--oculto";

/// `--pausa` (o `--pausa=30`, en minutos), para un atajo: con K-Lab ya abierto, pausa los turnos de la gráfica o, si ya lo
/// estaban, los reanuda. No abre la ventana.
const PAUSA: &str = "--pausa";

/// `--liberar`, también para un atajo: descarga de la gráfica los modelos que nadie esté usando.
const LIBERAR: &str = "--liberar";

/// Descarga todo lo que no use ningún turno.
pub fn liberar(app: &AppHandle) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let st = app.state::<App>();
        st.reparto.liberar(&st, None).await;
    });
}

fn pausa_pedida(args: &[String]) -> Option<u32> {
    let a = args.iter().find_map(|a| a.strip_prefix(PAUSA))?;
    Some(a.trim_start_matches('=').parse().unwrap_or(0))
}

pub struct App {
    pub raiz: Raiz,
    pub datos: datos::Datos,
    programas: RwLock<Vec<Programa>>,
    errores: RwLock<Vec<String>>,
    sondeo: Mutex<Sondeo>,
    entorno: Mutex<Vec<Comprobacion>>,
    /// Lo medido en la última hora (las gráficas de Rendimiento).
    pub historia: historia::Historia,
    /// Versión, dependencias, disco y modelos: lo que tarda en saberse.
    pub detalles: detalle::Detalles,
    pub novedades: novedades::Novedades,
    /// Los modelos y herramientas que van saliendo (la página «Novedades»).
    pub noticias: noticias::Noticias,
    /// Los modelos que han cambiado en su página, y los de antes que se guardan.
    pub act_modelos: act_modelos::ActModelos,
    /// Las actualizaciones en marcha y cómo acabaron.
    pub trabajos: actualizar::Trabajos,
    /// Los modelos de lenguaje, que pasan por K-Lab.
    pub llm: llm::Llm,
    /// Los turnos de la gráfica.
    pub reparto: reparto::Reparto,
    /// Hacer sitio entre los programas que no piden turno.
    pub huecos: hueco::Huecos,
    /// Cerrar lo que abre K-Lab cuando ya no se usa.
    pub reposo: reposo::Reposo,
    /// Las pruebas para comparar modelos.
    pub sandbox: sandbox::Sandbox,
    direcciones: Mutex<Option<(Instant, Vec<Direccion>)>>,
    interfaz: String,
}

/// Una dirección por la que se puede entrar a la web de K-Lab.
#[derive(Clone, Serialize)]
struct Direccion {
    /// Dónde: «Este PC», el nombre de la tarjeta de red o «Desde fuera».
    nombre: String,
    url: String,
}

/// Todo lo que enseña la interfaz, de una vez.
#[derive(Serialize)]
pub struct Foto {
    version: &'static str,
    raiz: String,
    repo: String,
    /// Por dónde se entra a la web: este PC, cada red y desde fuera (KobaNet).
    direcciones: Vec<Direccion>,
    categorias: &'static [&'static str],
    /// Los textos de las categorías cambiados desde K-Lab.
    textos: std::collections::BTreeMap<String, String>,
    sistema: Sistema,
    programas: Vec<Ficha>,
    errores: Vec<String>,
    /// Cambia con cada versión de la interfaz: una página abierta desde antes sabe que es vieja.
    interfaz: String,
    /// Lo que le pasa al propio K-Lab.
    avisos: Vec<avisos::Aviso>,
    /// Los programas que no arrancaron la última vez.
    caidos: Vec<notificar::Caido>,
    /// Los que llevan un rato esperando la gráfica, y por qué.
    esperas: Vec<Espera>,
    disco: Disco,
    entorno: Vec<Comprobacion>,
    /// Los turnos y lo medido de la gráfica. Nada si el reparto lo lleva otro programa.
    gpu: Option<Value>,
    /// Programas que necesitan sitio en la gráfica: si se cierra otro o no.
    huecos: Vec<hueco::Pregunta>,
    /// Los modelos con archivos nuevos, los que se están bajando y los de antes que se guardan.
    modelos: Value,
    /// La prueba del Sandbox en marcha, o la que ha acabado sin que se haya visto.
    sandbox: Value,
    /// Los minutos sin uso generales: para descargar un modelo y para cerrar lo que ha abierto K-Lab.
    sin_uso: SinUso,
}

#[derive(Serialize)]
struct Espera {
    cliente: String,
    motivo: String,
}

/// El disco donde está K-Lab. `poco`: no queda sitio para bajar un modelo grande con holgura.
#[derive(Serialize)]
struct Disco {
    unidad: String,
    libre: u64,
    poco: bool,
}

const DISCO_POCO: u64 = 50 << 30;

#[derive(Serialize)]
struct SinUso {
    descargar_min: u32,
    cerrar_min: u32,
}

impl Foto {
    /// Si algún programa ocupa al menos esto de la gráfica. Los motores no cuentan: lo que cargan va por turnos, y uno de
    /// ellos es el que escribe los resúmenes.
    fn ocupada(&self, mb: u64) -> bool {
        self.programas.iter().any(|p| p.programa.categoria != "Motores" && p.ahora.vram_mb >= mb)
    }
}

#[derive(Serialize)]
struct Ficha {
    #[serde(flatten)]
    programa: Programa,
    /// La carpeta ya expandida.
    ruta: String,
    /// El manifiesto, relativo al repo.
    manifiesto: String,
    ahora: Estado,
    avisos: Vec<String>,
    /// La forma de arrancar elegida (posición en `arrancar`).
    elegido: usize,
    /// Cambia cuando cambia su imagen; sin imagen, vacío.
    imagen: Option<String>,
    /// Lo que se ha cambiado desde K-Lab (para poder volver a lo del manifiesto).
    cambiado: Cambiado,
    /// Su consola (si K-Lab lo ha arrancado con ella) y sus registros.
    registros: Vec<Registro>,
    nuevo: Option<Nuevo>,
    /// Se está mirando ahora si hay versiones nuevas.
    mirando: bool,
    /// La actualización en marcha, o la última que acabó.
    trabajo: Option<actualizar::Trabajo>,
    /// La versión a la que se puede volver.
    anterior: Option<String>,
    /// Su trato en la gráfica; nada si no la usa o va por turnos.
    trato: Option<Trato>,
    /// Cuándo suelta su modelo y cuándo se cierra; nada si no es de los que abre K-Lab por una petición.
    reposo: Option<reposo::Ficha>,
}

#[derive(Serialize)]
struct Trato {
    prioridad: klab_core::hueco::Nivel,
    /// Minutos sin uso tras los que la suelta; 0, nunca.
    liberar_min: u32,
    /// Lo más que ha ocupado en sus últimas cargas, en MB.
    pico: Option<u32>,
}

/// Lo que hay nuevo, en pocas palabras (lo demás, con la orden `novedades`).
#[derive(Serialize)]
struct Nuevo {
    cuando: f64,
    ultima: String,
    hay: bool,
    avisar: bool,
    bytes: Option<u64>,
    /// Los nodos con versión nueva, sin los que dan un salto grande: esos no avisan, se ven en la ficha.
    nodos: usize,
    /// Los paquetes que se pueden subir ya.
    paquetes: usize,
    /// Lo que no se ha podido comprobar.
    fallos: Vec<novedades::Fallo>,
}

/// Un registro que se puede ver en la ficha: la consola que guarda K-Lab o uno que escribe el propio programa.
#[derive(Clone, Serialize)]
pub struct Registro {
    pub nombre: String,
    pub ruta: String,
    pub existe: bool,
    /// La consola de K-Lab (la salida de cuando lo arrancó él).
    pub consola: bool,
}

#[derive(Default, Serialize)]
struct Cambiado {
    descripcion: bool,
    carpetas: bool,
}

impl App {
    pub fn cargar(&self) {
        let (p, e) = manifiesto::cargar(&self.raiz);
        *self.programas.write() = p;
        *self.errores.write() = e;
        self.detalles.olvidar();
    }

    /// Los manifiestos, tal cual.
    pub fn manifiestos(&self) -> Vec<Programa> {
        self.programas.read().clone()
    }

    /// Un programa, con lo cambiado desde K-Lab encima de su manifiesto.
    pub fn programa(&self, id: &str) -> Option<Programa> {
        let p = self.programas.read().iter().find(|p| p.id == id).cloned()?;
        Some(self.datos.preferencias().programas.get(id).map_or(p.clone(), |c| c.aplicar(p)))
    }

    pub fn foto(&self) -> Foto {
        let pref = self.datos.preferencias();
        let mut s = self.sondeo.lock();
        s.refrescar();
        let lista: Vec<Programa> =
            self.programas.read().iter().map(|p| pref.programas.get(&p.id).map_or_else(|| p.clone(), |c| c.aplicar(p.clone()))).collect();
        let (estados, sistema) = (s.estados(&lista, &self.raiz), s.sistema());
        // Lo que sigue mira el disco, que puede tardar: sin tener parados a los demás que miden.
        drop(s);
        let mirando = self.novedades.mirando();
        let programas: Vec<Ficha> = lista
            .iter()
            .zip(estados)
            .map(|(p, ahora)| Ficha {
                cambiado: pref.programas.get(&p.id).map(|c| Cambiado { descripcion: c.descripcion.is_some(), carpetas: c.carpetas.is_some() }).unwrap_or_default(),
                programa: p.clone(),
                ruta: p.carpeta(&self.raiz).display().to_string(),
                manifiesto: format!("programas\\{}.toml", p.id),
                avisos: p.avisos(&self.raiz),
                elegido: pref.arrancar.get(&p.id).copied().filter(|i| *i < p.arrancar.len()).unwrap_or(0),
                imagen: self.datos.marca_icono(p, &self.raiz),
                registros: self.registros(p),
                nuevo: self.novedades.de(self.datos.dir(), &p.id).map(|d| {
                    let fallos = d.fallos();
                    let n = d.programa.unwrap_or_default();
                    Nuevo { cuando: d.cuando, ultima: n.ultima, hay: n.hay, avisar: n.avisar, bytes: n.bytes, nodos: d.nodos.iter().filter(|x| x.hay && !x.grande).count(), paquetes: d.paquetes.iter().filter(|x| x.retenido.is_empty()).count(), fallos }
                }),
                mirando: mirando.contains(&p.id),
                trabajo: self.trabajos.de(&p.id),
                reposo: self.reposo.ficha(p, ahora.procesos.iter().map(|x| x.pid), pref.programas.get(&p.id)),
                trato: hueco::elegible(self, p).then(|| {
                    let c = pref.programas.get(&p.id);
                    Trato { prioridad: c.and_then(|c| c.prioridad).unwrap_or_default(), liberar_min: c.and_then(|c| c.liberar_min).unwrap_or(0), pico: self.huecos.pico(&p.id) }
                }),
                anterior: actualizar::copia_de(self.datos.dir(), &p.id).map(|c| c.version),
                ahora,
            })
            .collect();
        let mut direcciones = self.direcciones();
        if let Some(r) = pref.remota.filter(|r| !r.is_empty()) {
            direcciones.push(Direccion { nombre: "Desde fuera".into(), url: r });
        }
        let caidos = notificar::caidos(|id| programas.iter().any(|p| p.programa.id == id && p.ahora.encendido));
        let libre = klab_core::disco::libre(&self.raiz.raiz).unwrap_or(u64::MAX);
        let esperas = self
            .reparto
            .con_leer(|a| a.llevan_esperando(notificar::ESPERA_LARGA_S))
            .into_iter()
            .map(|(_, cliente)| Espera { motivo: self.reparto.por_que_espera(&cliente), cliente })
            .collect();
        let f = Foto {
            interfaz: self.interfaz.clone(),
            avisos: avisos::ver(),
            caidos,
            esperas,
            disco: Disco { unidad: self.raiz.raiz.display().to_string().chars().take(2).collect(), libre, poco: libre < DISCO_POCO },
            version: env!("CARGO_PKG_VERSION"),
            raiz: self.raiz.raiz.display().to_string(),
            repo: self.raiz.repo.display().to_string(),
            direcciones,
            categorias: klab_core::CATEGORIAS,
            textos: pref.categorias.clone(),
            sistema,
            programas,
            errores: self.errores.read().clone(),
            entorno: self.entorno.lock().clone(),
            gpu: self.reparto.estado(),
            huecos: self.huecos.preguntas(),
            modelos: self.act_modelos.ver(self),
            sandbox: sandbox::para_el_menu(self),
            sin_uso: SinUso { descargar_min: self.reparto.sin_uso_min(), cerrar_min: pref.cerrar_min.unwrap_or(reposo::CERRAR_MIN) },
        };
        self.historia.apuntar(&f);
        f
    }

    /// Las de este PC. Cambian con K-Lab abierto (la WiFi, WireGuard): se miran cada poco.
    fn direcciones(&self) -> Vec<Direccion> {
        let mut d = self.direcciones.lock();
        match &*d {
            Some((t, v)) if t.elapsed() < Duration::from_secs(15) => v.clone(),
            _ => d.insert((Instant::now(), direcciones())).1.clone(),
        }
    }

    /// El estado de un programa ahora mismo.
    pub fn estado_de(&self, p: &Programa) -> Estado {
        let mut s = self.sondeo.lock();
        s.refrescar_ya();
        s.estados(std::slice::from_ref(p), &self.raiz).pop().unwrap_or_default()
    }

    /// Los procesos de ahora, con los programas y lo que usa cada uno.
    pub fn con_sondeo<T>(&self, f: impl FnOnce(&Sondeo, &[Programa], &[Estado]) -> T) -> T {
        let lista = self.manifiestos();
        let mut s = self.sondeo.lock();
        s.refrescar();
        let e = s.estados(&lista, &self.raiz);
        f(&s, &lista, &e)
    }

    /// Los procesos de la última vez que se miraron, sin volver a mirar.
    pub fn con_medido<T>(&self, f: impl FnOnce(&Sondeo) -> T) -> T {
        f(&self.sondeo.lock())
    }

    /// Cuándo arrancó un proceso.
    pub fn inicio_de(&self, pid: u32) -> Option<u64> {
        let mut s = self.sondeo.lock();
        s.inicio(pid).or_else(|| {
            s.refrescar_ya();
            s.inicio(pid)
        })
    }

    /// Dónde escucha el motor de los modelos de lenguaje.
    pub fn motor_llm(&self) -> Option<u16> {
        self.programas.read().iter().find_map(|p| p.pasarela.as_ref().map(|g| g.motor))
    }

    /// Qué recurso de la gráfica ocupa un modelo de lenguaje cargado. `None`: va en la CPU. El que va sin turno ocupa lo
    /// mismo que los suyos.
    pub fn recurso_llm(&self, modelo: &str) -> Option<String> {
        let l = self.programas.read();
        let g = l.iter().find_map(|p| p.pasarela.as_ref());
        if g.is_some_and(|g| g.en_cpu(modelo)) {
            return None;
        }
        let otro = if modelo.to_lowercase().contains("qwen4") { "qwen4" } else { "bonsai" };
        Some(g.and_then(|g| g.recurso(modelo)).unwrap_or(otro).to_string())
    }

    /// Los motores de voz que usan la gráfica: dónde escucha cada uno y su recurso.
    pub fn voces(&self) -> Vec<(u16, String)> {
        self.programas.read().iter().filter_map(|p| p.voz.as_ref()).filter_map(|v| Some((v.motor, v.recurso.clone()?))).collect()
    }

    pub fn puerto_comfyui(&self) -> Option<u16> {
        self.programas.read().iter().find(|p| p.gpu.iter().any(|g| g == "comfyui"))?.estado.puertos.first().copied()
    }

    /// De quién es un proceso: el programa (si es de uno) y cómo se llama.
    pub fn de_quien(&self, pid: u32) -> (Option<String>, String) {
        let lista = self.manifiestos();
        let mut s = self.sondeo.lock();
        s.refrescar_ya();
        let suyo = s.estados(&lista, &self.raiz).iter().position(|e| e.procesos.iter().any(|x| x.pid == pid)).map(|i| &lista[i]);
        match suyo {
            Some(p) => (Some(p.id.clone()), p.nombre.clone()),
            None => (None, s.nombre_de(pid).unwrap_or_else(|| "este PC".into())),
        }
    }

    /// Los registros por su nombre en la interfaz: los de un programa o los del propio K-Lab.
    pub fn registros_de(&self, id: &str) -> Option<Vec<Registro>> {
        if id != YO {
            return self.programa(id).map(|p| self.registros(&p));
        }
        let uno = |(anterior, nombre): (bool, &str)| {
            let ruta = acciones::archivo_consola(self.datos.dir(), YO, anterior);
            Registro { nombre: nombre.into(), existe: ruta.is_file(), ruta: ruta.display().to_string(), consola: false }
        };
        Some([(false, "K-Lab"), (true, "El de antes")].map(uno).into_iter().filter(|r| r.existe).collect())
    }

    /// La consola (la de esta vez y la anterior, si las hay) y los registros del manifiesto, en ese orden.
    pub fn registros(&self, p: &Programa) -> Vec<Registro> {
        let mut v = Vec::new();
        let con_consola = p.arrancar.iter().any(|a| a.consola.is_some());
        for (anterior, nombre) in [(false, "Consola"), (true, "Consola anterior")] {
            let ruta = acciones::archivo_consola(self.datos.dir(), &p.id, anterior);
            if (con_consola && !anterior) || ruta.is_file() {
                v.push(Registro { nombre: nombre.into(), existe: ruta.is_file(), ruta: ruta.display().to_string(), consola: true });
            }
        }
        let ruta = actualizar::registro(self.datos.dir(), &p.id);
        if ruta.is_file() {
            v.push(Registro { nombre: "Actualización".into(), existe: true, ruta: ruta.display().to_string(), consola: false });
        }
        for r in &p.registros {
            let ruta = p.carpeta_extra(&self.raiz, r);
            v.push(Registro { nombre: r.nombre.clone(), existe: ruta.is_file(), ruta: ruta.display().to_string(), consola: false });
        }
        v
    }

    pub fn revisar_entorno(&self, arreglar: bool, con_admin: bool) -> Vec<Comprobacion> {
        let r = entorno::revisar(&self.raiz, arreglar, con_admin).unwrap_or_else(|e| {
            vec![Comprobacion { seccion: "", indice: 0, temporal: false, grupo: "Entorno", que: "entorno.json".into(), resultado: entorno::Resultado::Mal, detalle: format!("{e:#}"), motivo: String::new() }]
        });
        *self.entorno.lock() = r.clone();
        r
    }
}

/// Las direcciones de la web: este PC y cada tarjeta de red (las privadas primero; sin las virtuales de Hyper-V).
fn direcciones() -> Vec<Direccion> {
    let puerto = web::puerto();
    let mut redes: Vec<_> = klab_core::red::direcciones().into_iter().filter(|(nombre, _)| !nombre.starts_with("vEthernet")).collect();
    redes.sort_by_key(|(_, ip)| (!ip.is_private(), ip.octets()[0] != 192));
    let mut v = vec![Direccion { nombre: "Este PC".into(), url: format!("http://localhost:{puerto}") }];
    v.extend(redes.into_iter().map(|(nombre, ip)| Direccion { nombre, url: format!("http://{ip}:{puerto}") }));
    v
}

/// La misma puerta para todo lo de la ventana: ver `ordenes.rs`.
#[tauri::command]
async fn api(handle: AppHandle, orden: String, args: Value) -> Result<Value, String> {
    tauri::async_runtime::spawn_blocking(move || ordenes::ejecutar(&handle, &orden, &args)).await.map_err(|e| e.to_string())?
}

/// Una copia de pruebas (`KLAB_PORT` puesto) no toca el arranque con Windows ni se queda como única instancia.
pub fn copia_de_pruebas() -> bool {
    std::env::var_os("KLAB_PORT").is_some()
}

/// Si la web de K-Lab escucha (la ventana carga la interfaz desde ella).
static WEB_LISTA: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Abre la ventana en una página (`#/descargas`).
fn mostrar_en(app: &AppHandle, pagina: &str) {
    let habia = app.get_webview_window("main").is_some();
    if !habia {
        *DESTINO.lock() = pagina.into();
    }
    mostrar(app);
    if habia && let Some(w) = app.get_webview_window("main") {
        let _ = w.eval(format!("location.hash = {}", serde_json::json!(pagina)));
    }
}

/// Por dónde empieza la ventana la primera vez que se abre.
static DESTINO: Mutex<String> = Mutex::new(String::new());

fn mostrar(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.unminimize();
        let _ = w.show();
        let _ = w.set_focus();
        return;
    }
    // La interfaz se carga desde la web de K-Lab en 127.0.0.1, no desde tauri.localhost: así las pestañas con la web de
    // cada programa (127.0.0.1:<puerto>) son del mismo sitio. ComfyUI, por ejemplo, rechaza con un 403 lo que le llega
    // de otro sitio (Sec-Fetch-Site: cross-site). «?ventana» le dice a la interfaz que está en la aplicación de
    // escritorio; las órdenes van por la web, igual que desde el navegador. Si la web no pudo abrir su puerto, la
    // interfaz que lleva el exe.
    let url = match WEB_LISTA.load(std::sync::atomic::Ordering::Relaxed) {
        true => format!("http://127.0.0.1:{}/?ventana{}", web::puerto(), std::mem::take(&mut *DESTINO.lock())).parse().map(WebviewUrl::External).unwrap_or(WebviewUrl::App("index.html".into())),
        false => WebviewUrl::App("index.html".into()),
    };
    let w = WebviewWindowBuilder::new(app, "main", url)
        .title("K-Lab")
        .inner_size(1400.0, 900.0)
        .min_inner_size(800.0, 560.0)
        .additional_browser_args(BROWSER_ARGS)
        // Para «Pegar» en el menú de los cuadros de texto, sin que pregunte.
        .enable_clipboard_access()
        .background_color(tauri::window::Color(13, 15, 20, 255))
        .center()
        .visible(false)
        // Los enlaces que abren otra página (también los de las webs de las pestañas), al navegador y no a una ventana
        // suelta sin barra. Lo que no es una web (`blob:`, `about:blank`) sí se abre aquí.
        .on_new_window(|url, _| match acciones::abrir_web(&url) {
            Ok(()) => tauri::webview::NewWindowResponse::Deny,
            Err(_) => tauri::webview::NewWindowResponse::Allow,
        })
        .build();
    match w {
        Ok(w) => {
            // Se coloca antes de enseñarla, para que no salte de sitio.
            ventana::recortar_menu(&w);
            if let Err(e) = ventana::restaurar(app, &w) {
                apunta!("no se pudo dejar la ventana como estaba: {e:#}");
            }
            let _ = w.show();
            let _ = w.set_focus();
        }
        Err(e) => apunta!("no se pudo abrir la ventana: {e}"),
    }
}

/// Lo que falla antes de que haya ventana donde decirlo.
fn no_arranca(motivo: &str) -> ! {
    use windows::Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MB_OK, MessageBoxW};
    apunta!("K-Lab no puede arrancar: {motivo}");
    if !copia_de_pruebas() {
        // SAFETY: los dos textos viven hasta que se cierra el cuadro.
        unsafe { MessageBoxW(None, &windows::core::HSTRING::from(motivo), windows::core::w!("K-Lab no puede arrancar"), MB_OK | MB_ICONERROR) };
    }
    std::process::exit(1)
}

/// Lo que falla por dentro, al registro y a los avisos: sin consola no lo vería nadie.
fn apuntar_fallos() {
    std::panic::set_hook(Box::new(|p| {
        let que = p.payload_as_str().unwrap_or("sin motivo");
        let donde = p.location().map_or(String::new(), |l| format!(" ({}:{})", l.file(), l.line()));
        apunta!("error interno en el hilo «{}»: {que}{donde}\n{}", std::thread::current().name().unwrap_or("sin nombre"), std::backtrace::Backtrace::capture());
        avisos::poner("error", Some(format!("K-Lab ha tenido un error interno: {que}{donde}. Está en su registro, en Ajustes.")));
    }));
}

/// Una copia al día de lo que guarda K-Lab: los ajustes, de dónde salió cada modelo, las pruebas del Sandbox y sus notas.
fn respaldar(app: &AppHandle) {
    let app = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(30));
        loop {
            aguantar(|| {
                let st = app.state::<App>();
                let (datos, sandbox) = (st.datos.dir(), st.raiz.raiz.join("Sandbox"));
                let mut otras = vec![("grafica".to_string(), datos.join("grafica")), (r"sandbox\Pruebas".into(), sandbox.join("Pruebas"))];
                let resultados = std::fs::read_dir(sandbox.join("Resultados")).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.is_dir());
                otras.extend(resultados.map(|p| (format!(r"sandbox\Resultados\{}", p.file_name().unwrap_or_default().display()), p)));
                let r = guardado::respaldar(datos, &otras, &diario::hora()[..10]);
                avisos::poner("respaldo", r.err().map(|e| format!("No se ha podido hacer la copia de hoy de los datos de K-Lab: {e:#}")));
            });
            std::thread::sleep(Duration::from_secs(3600));
        }
    });
}

/// La web de K-Lab en su puerto y, con ella, la de casa por HTTPS. Si lo tiene otro programa, se espera a que lo suelte.
fn poner_web(app: &AppHandle) {
    let app = app.clone();
    let servir = |app: &AppHandle, l| {
        WEB_LISTA.store(true, std::sync::atomic::Ordering::Relaxed);
        avisos::poner("web", None);
        tauri::async_runtime::spawn(web::servir(app.clone(), l));
        // Una copia de pruebas, solo si se le da su puerto.
        if !copia_de_pruebas() || std::env::var_os("KLAB_HTTPS_PORT").is_some() {
            casa::servir(app.state::<App>().datos.dir().to_path_buf(), web::router(app.clone()));
        }
    };
    let probar = || web::escuchar().inspect_err(|e| avisos::poner("web", Some(format!("La web de K-Lab no está disponible: el puerto {} no se puede usar ({e}). Se sigue probando.", web::puerto())))).ok();
    if let Some(l) = probar() {
        return servir(&app, l);
    }
    std::thread::spawn(move || {
        loop {
            std::thread::sleep(Duration::from_secs(10));
            if let Some(l) = probar() {
                return servir(&app, l);
            }
        }
    });
}

/// Un poco por delante de los demás: K-Lab usa muy poca CPU, pero mirar los procesos con el PC a tope (una actualización, un
/// juego) le llevaba segundos, y parecía que no respondía. Lo que abre no lo hereda: va con la normal.
fn con_prioridad() {
    use windows::Win32::System::Threading::{ABOVE_NORMAL_PRIORITY_CLASS, GetCurrentProcess, SetPriorityClass};
    // SAFETY: el identificador de este mismo proceso, que no hay que cerrar.
    if let Err(e) = unsafe { SetPriorityClass(GetCurrentProcess(), ABOVE_NORMAL_PRIORITY_CLASS) } {
        apunta!("no se ha podido subir la prioridad de K-Lab: {e}");
    }
}

fn main() {
    apuntar_fallos();
    con_prioridad();
    let exe = std::env::current_exe().expect("¿dónde está el exe?");
    let Some(raiz) = Raiz::buscar(exe.parent().unwrap_or(&exe)).or_else(|| Raiz::buscar(&std::env::current_dir().unwrap_or_default())) else {
        no_arranca("No encuentra su repo (entorno.json y programas) junto al exe ni en la carpeta actual. KLAB_REPO lo fija.");
    };
    let mut builder = tauri::Builder::default();
    if !copia_de_pruebas() {
        builder = builder.plugin(tauri_plugin_single_instance::init(|app, args, _| match pausa_pedida(&args) {
            None if comando::leer(args.get(1..).unwrap_or_default()).is_some() => {
                if let Some(c) = comando::leer(&args[1..]) {
                    comando::lanzar(app, c);
                }
            }
            None if args.iter().any(|a| a == LIBERAR) => liberar(app),
            Some(min) => {
                let pausado = app.state::<App>().reparto.con_leer(|a| a.bloqueo.pausa);
                app.state::<App>().reparto.con(|a| if pausado && min == 0 { a.reanudar() } else { a.pausar(Some(f64::from(min))) });
            }
            None => mostrar(app),
        }));
    }
    builder
        .plugin(tauri_plugin_autostart::init(tauri_plugin_autostart::MacosLauncher::LaunchAgent, Some(vec![OCULTO])))
        .setup(move |app| {
            let datos = datos::Datos::new(&raiz);
            // Aquí y no antes: abierto por segunda vez no pasa de `build`, y no toca el registro del que ya está.
            diario::abrir(&acciones::archivo_consola(datos.dir(), YO, false));
            apunta!("K-Lab {} arranca", env!("CARGO_PKG_VERSION"));
            cuentas::cargar(datos.dir(), &raiz.raiz);
            let reparto = reparto::Reparto::new(datos.dir());
            let huecos = hueco::Huecos::new(datos.dir());
            let reposo = reposo::Reposo::new(datos.dir());
            let st = App {
                datos,
                raiz,
                programas: Default::default(),
                errores: Default::default(),
                sondeo: Mutex::new(Sondeo::new()),
                entorno: Default::default(),
                historia: Default::default(),
                detalles: Default::default(),
                novedades: Default::default(),
                noticias: Default::default(),
                act_modelos: Default::default(),
                trabajos: Default::default(),
                llm: Default::default(),
                reparto,
                huecos,
                reposo,
                sandbox: Default::default(),
                direcciones: Default::default(),
                // Su portada nombra los archivos por su huella: vale ella misma como marca.
                interfaz: app.asset_resolver().get("index.html".into()).map_or(String::new(), |a| format!("{:x}", a.bytes.iter().fold(0u64, |h, b| h.wrapping_mul(31).wrapping_add(u64::from(*b))))),
            };
            st.cargar();
            app.manage(st);
            historia::vigilar(app.handle().clone());
            if !copia_de_pruebas() {
                novedades::vigilar(app.handle().clone());
                noticias::vigilar(app.handle().clone());
                act_modelos::vigilar(app.handle().clone());
            }
            // Al arrancar se revisa el entorno y se rehace lo que falte (una copia de pruebas solo lo mira).
            let handle = app.handle().clone();
            std::thread::spawn(move || {
                let r = handle.state::<App>().revisar_entorno(!copia_de_pruebas(), false);
                for c in r.iter().filter(|c| c.resultado != entorno::Resultado::Bien) {
                    apunta!("entorno: {:?} {} {}", c.resultado, c.que, c.detalle);
                }
            });
            api_gpu::vigilar(app.handle().clone());
            llm::vigilar(app.handle().clone());
            reposo::vigilar(app.handle().clone());
            notificar::vigilar(app.handle().clone());
            act_modelos::reanudar(app.handle().clone());
            poner_web(app.handle());
            respaldar(app.handle());
            // El tamaño y el sitio de la ventana, cada pocos segundos.
            let handle = app.handle().clone();
            std::thread::spawn(move || {
                loop {
                    std::thread::sleep(Duration::from_secs(3));
                    let r = aguantar(|| ventana::recordar(&handle));
                    // Una vez, y no cada tres segundos.
                    avisos::poner("ventana", r.and_then(Result::err).map(|e| format!("No se puede guardar cómo se dejó la ventana: {e:#}")));
                }
            });
            // Abierto con `K-Lab <nombre>`: lo hace, sin enseñar la ventana.
            let pedido = comando::leer(&std::env::args().skip(1).collect::<Vec<_>>());
            let con_comando = pedido.is_some();
            if let Some(c) = pedido {
                comando::lanzar(app.handle(), c);
            }
            if copia_de_pruebas() {
                // KLAB_OCULTO: ni siquiera la ventana (las pruebas van por la web).
                if std::env::var_os("KLAB_OCULTO").is_none() {
                    mostrar(app.handle());
                }
                return Ok(());
            }

            bandeja::poner(app.handle())?;

            // Si arranca con Windows, que sea este exe, esté donde esté. Si se quitó, no se vuelve a poner.
            let auto = app.autolaunch();
            if auto.is_enabled().unwrap_or(false) {
                auto.enable().inspect_err(|e| apunta!("arranque con Windows: {e:#}")).ok();
            }
            if !con_comando && !std::env::args().any(|a| a == OCULTO || a == LIBERAR || a.starts_with(PAUSA)) {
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
                let _ = ventana::recordar(w.app_handle());
                let _ = w.hide();
            }
        })
        .invoke_handler(tauri::generate_handler![api])
        .build(tauri::generate_context!())
        .unwrap_or_else(|e| no_arranca(&format!("{e}")))
        .run(|_, e| {
            // Sin ventanas sigue en la bandeja: solo se sale con «Salir», que trae un código.
            if let RunEvent::ExitRequested { code: None, api, .. } = e
                && !copia_de_pruebas()
            {
                api.prevent_exit();
            }
        });
}
