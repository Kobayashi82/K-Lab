//! Pasar una prueba a unos modelos: de uno en uno y entera antes de seguir con el siguiente.
//!
//! Los GGUF los carga un `llama-server` propio, en un puerto libre; los de Llama-Swap, Llama-Swap; los de voz, un motor propio. Con la gráfica se pide un
//! turno de fondo que la ocupa entera: si otro programa la necesita, se suelta y ese modelo se repite desde el principio
//! cuando vuelva a tocar, porque unas medidas a medias no valen.

use std::io::{BufRead, BufReader};
use std::os::windows::{io::AsRawHandle, process::CommandExt};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::sync::Arc;
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail, ensure};
use parking_lot::Mutex;
use serde::Serialize;
use serde_json::{Value, json};
use tauri::{AppHandle, Manager};

use super::{Carpetas, Donde, HUECO, Modelo, Pasada, Prueba, Respuesta, Sandbox, Tipo, comfy, decidir, embeddings, id_de_pasada, voz};
use crate::{
    App, gpu, llm,
    novedades::ahora,
    reparto::{self, TurnoPropio},
};

const CLIENTE: &str = "Sandbox";
const CREATE_NO_WINDOW: u32 = 0x0800_0000;
/// Lo que puede tardar un modelo en cargar: uno de 20 GB desde un disco lento, varios minutos.
const ESPERA_CARGA: Duration = Duration::from_secs(900);
/// Lo que se espera a que los demás suelten la gráfica.
const ESPERA_SITIO: Duration = Duration::from_secs(40);

#[derive(Clone, Serialize)]
struct Paso {
    modelo: Modelo,
    donde: Donde,
    /// `espera`, `prepara`, `turno`, `carga`, `responde`, `bien`, `mal` o `parado`.
    estado: &'static str,
    /// Los textos que lleva.
    hechos: usize,
    mensaje: String,
}

#[derive(Clone, Serialize)]
pub struct Marcha {
    prueba: String,
    nombre: String,
    textos: usize,
    inicio: f64,
    fin: Option<f64>,
    pasos: Vec<Paso>,
    #[serde(skip)]
    parar: Arc<AtomicBool>,
}

pub struct ComoVa {
    pub prueba: String,
    pub nombre: String,
    pub inicio: f64,
    pub fin: Option<f64>,
    pub bien: usize,
    pub mal: usize,
    pub parada: bool,
    /// Cuánto lleva, de 0 a 100.
    pub va: f64,
}

impl Sandbox {
    pub fn ver(&self) -> Option<Marcha> {
        self.marcha.lock().clone()
    }

    /// Cómo va o cómo ha acabado la última, para avisar.
    pub fn como_va(&self) -> Option<ComoVa> {
        let m = self.marcha.lock();
        let m = m.as_ref()?;
        let cuantos = |e: &str| m.pasos.iter().filter(|p| p.estado == e).count();
        Some(ComoVa { prueba: m.prueba.clone(), nombre: m.nombre.clone(), inicio: m.inicio, fin: m.fin, bien: cuantos("bien"), mal: cuantos("mal"), parada: m.parar.load(Relaxed), va: 100.0 * m.pasos.iter().map(|p| if matches!(p.estado, "bien" | "mal" | "parado") { 1.0 } else { p.hechos as f64 / m.textos.max(1) as f64 }).sum::<f64>() / m.pasos.len().max(1) as f64 })
    }

    pub fn en_marcha(&self, prueba: &str) -> bool {
        self.marcha.lock().as_ref().is_some_and(|m| m.fin.is_none() && m.prueba == prueba)
    }

    pub fn parar(&self) {
        if let Some(m) = &*self.marcha.lock() {
            m.parar.store(true, Relaxed);
        }
    }

    fn paso(&self, i: usize, f: impl FnOnce(&mut Paso)) {
        if let Some(p) = self.marcha.lock().as_mut().and_then(|m| m.pasos.get_mut(i)) {
            f(p);
        }
    }
}

pub fn empezar(handle: &AppHandle, prueba: Prueba, modelos: Vec<(Modelo, Donde)>) -> Result<()> {
    let app = handle.state::<App>();
    let parar = Arc::new(AtomicBool::new(false));
    {
        let mut m = app.sandbox.marcha.lock();
        ensure!(m.as_ref().is_none_or(|m| m.fin.is_some()), "ya hay una prueba en marcha");
        let pasos = modelos.iter().map(|(x, d)| Paso { modelo: x.clone(), donde: *d, estado: "espera", hechos: 0, mensaje: String::new() }).collect();
        *m = Some(Marcha { prueba: prueba.id.clone(), nombre: prueba.nombre.clone(), textos: prueba.textos.len(), inicio: ahora(), fin: None, pasos, parar: parar.clone() });
    }
    let h = handle.clone();
    std::thread::spawn(move || {
        let app = h.state::<App>();
        for (i, (modelo, donde)) in modelos.iter().enumerate() {
            let fin = loop {
                if parar.load(Relaxed) {
                    break ("parado", String::new());
                }
                // Que un fallo inesperado no deje la prueba «en marcha» para siempre.
                let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| uno(&h, &prueba, modelo, *donde, i, &parar))).unwrap_or_else(|_| Err(anyhow::anyhow!("error interno de K-Lab")));
                match r {
                    Ok(Some(())) => break ("bien", String::new()),
                    // Le han quitado la gráfica: otra vez, desde el principio.
                    Ok(None) => app.sandbox.paso(i, |p| (p.estado, p.hechos, p.mensaje) = ("turno", 0, "Otro programa ha necesitado la gráfica: este modelo se repite.".into())),
                    Err(_) if parar.load(Relaxed) => break ("parado", String::new()),
                    Err(e) => break ("mal", format!("{e:#}")),
                }
            };
            app.sandbox.paso(i, |p| (p.estado, p.mensaje) = fin);
        }
        if let Some(m) = app.sandbox.marcha.lock().as_mut() {
            m.fin = Some(ahora());
        }
    });
    Ok(())
}

// ---------- El motor de un modelo ----------

/// Lo que hace responder a un modelo, y cómo pararlo.
enum Motor {
    /// Un `llama-server` nuestro, o un motor de voz.
    Propio { hijo: Mutex<Child>, pid: u32, registro: PathBuf, trabajo: Trabajo },
    Swap { puerto: u16, modelo: String },
    Comfy(comfy::Comfy),
}

impl Motor {
    fn parar(&self) {
        match self {
            Motor::Propio { hijo, trabajo, .. } => {
                trabajo.terminar();
                let mut h = hijo.lock();
                let _ = h.kill();
                let _ = h.wait();
            }
            Motor::Swap { puerto, modelo } => {
                let _ = gpu::enviar_a(&format!("http://127.0.0.1:{puerto}/api/models/unload/{modelo}"), None);
            }
            Motor::Comfy(c) => c.parar(),
        }
    }

    /// El proceso que lleva el modelo, para medirlo.
    fn pid(&self) -> Option<u32> {
        match self {
            Motor::Propio { pid, .. } => Some(*pid),
            Motor::Comfy(c) => c.pid(),
            Motor::Swap { puerto, modelo } => {
                let v = gpu::leer_de(&format!("http://127.0.0.1:{puerto}/running"))?;
                let m = v["running"].as_array()?.iter().find(|m| m["model"] == modelo.as_str())?;
                klab_core::red::pid_que_escucha(m["proxy"].as_str()?.trim_end_matches('/').rsplit(':').next()?.parse().ok()?)
            }
        }
    }
}

/// Al acabar, bien o mal, el modelo deja la memoria.
struct Encendido(Arc<Motor>);

impl Drop for Encendido {
    fn drop(&mut self) {
        self.0.parar();
    }
}

/// Un proceso que lanza el Sandbox y todos los que lance él: se cierran juntos, y también si K-Lab se cierra de golpe.
pub struct Trabajo(windows::Win32::Foundation::HANDLE);

// SAFETY: es un identificador de Windows, que vale en cualquier hilo.
unsafe impl Send for Trabajo {}
// SAFETY: lo mismo.
unsafe impl Sync for Trabajo {}

impl Trabajo {
    fn terminar(&self) {
        // SAFETY: el identificador está abierto hasta que se suelta.
        let _ = unsafe { windows::Win32::System::JobObjects::TerminateJobObject(self.0, 1) };
    }
}

impl Drop for Trabajo {
    fn drop(&mut self) {
        // SAFETY: es suyo y no se vuelve a usar.
        let _ = unsafe { windows::Win32::Foundation::CloseHandle(self.0) };
    }
}

/// Mientras no se suelte lo que devuelve, el proceso vive; después, o si K-Lab se cierra, acaba.
pub fn atar(hijo: &Child) -> Result<Trabajo> {
    use windows::Win32::Foundation::HANDLE;
    use windows::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE, JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation, SetInformationJobObject,
    };
    // SAFETY: un trabajo sin nombre; la estructura y su tamaño son los que pide la llamada, y los identificadores están abiertos.
    // Al cerrarse el suyo, también si K-Lab acaba de golpe, Windows termina lo que haya dentro.
    unsafe {
        let t = Trabajo(CreateJobObjectW(None, None).context("no se ha podido atar el motor a K-Lab")?);
        let mut i = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        i.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        SetInformationJobObject(t.0, JobObjectExtendedLimitInformation, std::ptr::from_ref(&i).cast(), size_of_val(&i) as u32)?;
        AssignProcessToJobObject(t.0, HANDLE(hijo.as_raw_handle())).context("no se ha podido atar el motor a K-Lab")?;
        Ok(t)
    }
}

/// Saca un archivo de la memoria que Windows usa de caché: abrirlo sin ella la vacía. Así, en frío es en frío también para
/// el que se acaba de usar o de bajar.
pub fn enfriar(f: &Path) {
    use std::os::windows::fs::OpenOptionsExt;
    const FILE_FLAG_NO_BUFFERING: u32 = 0x2000_0000;
    let _ = std::fs::OpenOptions::new().read(true).custom_flags(FILE_FLAG_NO_BUFFERING).open(f);
}

/// Los trozos de un GGUF partido; si no lo está, él.
fn trozos(f: &Path) -> Vec<PathBuf> {
    let n = f.file_name().unwrap_or_default().to_string_lossy().into_owned();
    let Some((base, _)) = n.split_once("-00001-of-") else { return vec![f.into()] };
    let dir = f.parent().unwrap_or(f);
    std::fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.file_name().is_some_and(|x| x.to_string_lossy().starts_with(&format!("{base}-0")))).collect()
}

pub fn agente() -> ureq::Agent {
    // Sin tope de tiempo: una respuesta larga en la CPU puede tardar mucho. Para cortarla se cierra el motor.
    ureq::Agent::config_builder().http_status_as_error(false).proxy(None).build().into()
}

/// Por qué se ha caído el motor: su primer error (los de después son consecuencia suya) o, si no hay, lo último que ha dicho.
fn por_que(registro: &str) -> String {
    static MARCA: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| regex::Regex::new(r"^[\d.]+ [A-Z] ").unwrap());
    let l: Vec<&str> = registro.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
    let malo = |l: &&&str| ["error", "failed", "invalid"].iter().any(|x| l.to_lowercase().contains(x));
    l.iter().find(malo).or(l.last()).map_or("no ha dicho por qué".into(), |l| MARCA.replace(l, "").trim().chars().take(300).collect())
}

/// La VRAM que va a ocupar, a ojo: el archivo, el contexto y lo que necesita para calcular. El que no cabe entero se
/// reparte con la CPU, y le vale con lo que haya.
fn ocupara(m: &Modelo, p: &Prueba, presupuesto: u32) -> u32 {
    // Con lo que ve las imágenes y lo que le ocupa mirarlas.
    let mib = m.bytes.unwrap_or(0) / 1_048_576 + if p.tipo == Tipo::Texto && p.imagenes() > 0 { 1200 } else { 0 };
    let n = mib + mib / 10 + 600 + u64::from(p.ajustes.contexto) / 16;
    if n > u64::from(presupuesto) { 9000.min(presupuesto) } else { n as u32 }
}

/// Qué parte del modelo está en la gráfica, en %, según lo que reserva llama.cpp. No por las capas: de un MoE puede tenerlas
/// todas «en la gráfica» y los expertos en la RAM. El que cabe entero es el 100 %, aunque las tablas de palabras se queden
/// siempre en la RAM.
fn en_grafica(registro: &str) -> Option<u32> {
    if registro.contains("of free device memory, no changes needed") {
        return Some(100);
    }
    static RE: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| regex::Regex::new(r"(\S+) model buffer size =\s*([\d.]+) MiB").unwrap());
    let (mut suya, mut toda) = (0.0, 0.0);
    for c in RE.captures_iter(registro) {
        let mib: f64 = c[2].parse().unwrap_or(0.0);
        toda += mib;
        if c[1].starts_with("CUDA") && !c[1].contains("Host") {
            suya += mib;
        }
    }
    (toda > 0.0).then(|| (suya / toda * 100.0).round() as u32)
}

fn leer_registro(f: &Path) -> String {
    String::from_utf8_lossy(&std::fs::read(f).unwrap_or_default()).into_owned()
}

// ---------- Un modelo ----------

/// Lo que mira el vigilante mientras el modelo trabaja.
#[derive(Default)]
struct Vigia {
    acabado: AtomicBool,
    cortado: AtomicBool,
    acompanado: AtomicBool,
    vram: AtomicU64,
    ram: AtomicU64,
}

/// Lo que se dijo que iba a ocupar ComfyUI es solo para esta prueba.
struct Medida<'a>(&'a App);

impl Drop for Medida<'_> {
    fn drop(&mut self) {
        self.0.reparto.con(|a| a.a_medida.remove("comfyui"));
    }
}

/// `None`: le han quitado la gráfica y hay que repetirlo.
fn uno(h: &AppHandle, prueba: &Prueba, modelo: &Modelo, donde: Donde, i: usize, parar: &Arc<AtomicBool>) -> Result<Option<()>> {
    let st = h.state::<App>();
    let app: &App = &st;
    let swap = modelo.clave.strip_prefix("swap:");
    let pasarela = llm::motor(app);
    let de_voz = if modelo.clave.starts_with("voz:") { Some(voz::Motor::de(app, &modelo.clave)?) } else { None };
    // Un flujo se prepara antes de pedir la gráfica: abrir ComfyUI y convertirlo no la usan.
    let flujo = if modelo.clave.starts_with("flujo:") {
        app.sandbox.paso(i, |p| (p.estado, p.mensaje) = ("prepara", "Preparando el flujo en ComfyUI.".into()));
        let c = comfy::Comfy::abrir(h)?;
        let g = comfy::preparar(h, &c, modelo, prueba.aumento, &|| !parar.load(Relaxed))?;
        comfy::montar(app, &g, prueba)?;
        app.sandbox.paso(i, |p| p.mensaje.clear());
        Some((c, g))
    } else {
        None
    };

    // El turno. El de Llama-Swap lleva también su recurso: si no, el reparto lo descargaría para hacer sitio.
    let mut recursos = vec!["sandbox".to_string()];
    if flujo.is_some() {
        recursos.push("comfyui".into());
    }
    recursos.extend(swap.and_then(|m| app.recurso_llm(m)));
    let _medida = Medida(app);
    let turno: Option<TurnoPropio> = if donde == Donde::Grafica || swap.is_some() || flujo.is_some() {
        app.sandbox.paso(i, |p| p.estado = "turno");
        // Los de Llama-Swap y ComfyUI ya cuentan con lo suyo.
        let mib = if swap.is_some() || flujo.is_some() { 0 } else if let Some((m, _)) = &de_voz { m.mib } else { ocupara(modelo, prueba, app.reparto.con_leer(|a| a.aj.presupuesto_mib)) };
        app.reparto.con(|a| {
            a.a_medida.insert("sandbox".into(), mib);
            // ComfyUI llena la gráfica si puede, pero le vale con lo que haya: con lo normal no entraría nunca si hay algo abierto.
            if flujo.is_some() {
                a.a_medida.insert("comfyui".into(), 9000.min(a.aj.presupuesto_mib));
            }
        });
        let seguir = || {
            let m = app.reparto.por_que_espera(CLIENTE);
            if !m.is_empty() {
                app.sandbox.paso(i, |p| p.mensaje = m);
            }
            !parar.load(Relaxed)
        };
        match tauri::async_runtime::block_on(reparto::turno_de_fondo(h, &recursos, CLIENTE, seguir)).map_err(anyhow::Error::msg)? {
            Some(t) => Some(t),
            None => return Ok(None),
        }
    } else {
        None
    };
    app.sandbox.paso(i, |p| (p.estado, p.mensaje) = ("carga", String::new()));
    if turno.is_some() {
        // Fuera todo lo que haya cargado, aunque quepa: se mide con la gráfica para él.
        tauri::async_runtime::block_on(app.reparto.liberar(app, None));
        let fin = Instant::now() + ESPERA_SITIO;
        while app.reparto.hay_mas_que(&recursos) && Instant::now() < fin && !parar.load(Relaxed) {
            std::thread::sleep(Duration::from_millis(200));
        }
    }

    // El motor, desde cero.
    let (flujo, comfy) = flujo.map_or((None, None), |(c, g)| (Some(g), Some(c)));
    let (motor, base, nombre, inicio) = match swap {
        _ if comfy.is_some() => {
            let c = comfy.context("falta ComfyUI")?;
            let avisar = || app.sandbox.paso(i, |p| p.mensaje = "ComfyUI está generando otra cosa: se espera a que acabe.".into());
            c.esperar_libre(&|| !parar.load(Relaxed) && turno.as_ref().is_none_or(TurnoPropio::activo), &avisar)?;
            app.sandbox.paso(i, |p| p.mensaje.clear());
            if let Some(g) = &flujo {
                c.enfriar(app, &g.g);
            }
            (Arc::new(Motor::Comfy(c)), String::new(), String::new(), Instant::now())
        }
        Some(m) => {
            let (p, g) = pasarela.context("no hay ningún motor de modelos")?;
            tauri::async_runtime::block_on(llm::asegurar(h, &p, g.motor)).map_err(anyhow::Error::msg)?;
            let motor = Arc::new(Motor::Swap { puerto: g.motor, modelo: m.into() });
            motor.parar();
            let nombre = if !prueba.ajustes.pensar && super::sin_pensar(app, m) { format!("{m}:nothink") } else { m.to_string() };
            (motor, format!("http://127.0.0.1:{}", g.motor), nombre, Instant::now())
        }
        None => {
            let puerto = std::net::TcpListener::bind("127.0.0.1:0")?.local_addr()?.port();
            let c = match &de_voz {
                Some((m, _)) => m.orden(app, puerto, donde, true)?,
                None => llama(app, prueba, modelo, donde, puerto)?,
            };
            let (motor, inicio) = lanzar(app, c, "sandbox")?;
            (motor, format!("http://127.0.0.1:{puerto}"), modelo.nombre.clone(), inicio)
        }
    };
    let motor = Encendido(motor);
    let vigia = Arc::new(Vigia::default());
    let hilo = {
        let (h, v, m, parar) = (h.clone(), vigia.clone(), motor.0.clone(), parar.clone());
        std::thread::spawn(move || {
            vigilar(&h, &v, &m, turno.as_ref(), &parar);
            turno
        })
    };
    // Si algo falla por medio, que no se quede vigilando con el turno cogido.
    let _ya = crate::al_salir(|| vigia.acabado.store(true, Relaxed));

    let id = id_de_pasada(modelo);
    let carpeta = Carpetas::de(app).resultados.join(&prueba.id).join(&id);
    let r = (|| -> Result<Pasada> {
        let sigue = || !parar.load(Relaxed) && !vigia.cortado.load(Relaxed);
        let pasada = |carga_s: f64, frio_s: f64, caliente_s: f64, respuestas: Vec<Respuesta>| Pasada {
            id: id.clone(),
            cuando: ahora(),
            huella: prueba.huella(),
            prueba: prueba.clone(),
            modelo: modelo.clone(),
            donde,
            carga_s,
            frio_s,
            caliente_s,
            tps: 0.0,
            dimensiones: None,
            vram_mb: 0,
            ram_mb: 0,
            en_grafica: None,
            acompanado: false,
            respuestas,
        };
        if let (Motor::Comfy(c), Some(g)) = (&*motor.0, &flujo) {
            app.sandbox.paso(i, |p| p.estado = "responde");
            let x = comfy::pasar(app, c, g, prueba, &carpeta, &sigue, &|n| app.sandbox.paso(i, |p| p.hechos = n))?;
            return Ok(pasada(0.0, x.frio_s, x.caliente_s, x.respuestas));
        }
        esperar_carga(&motor.0, &base, swap, if de_voz.is_some() { "/estado" } else { "/health" }, &vigia)?;
        if de_voz.is_some() {
            voz::cargar(app, &base, prueba)?;
        }
        let carga_s = inicio.elapsed().as_secs_f64();
        app.sandbox.paso(i, |p| p.estado = "responde");
        let en_grafica = || match &*motor.0 {
            Motor::Propio { registro, .. } if donde == Donde::Grafica => en_grafica(&leer_registro(registro)),
            _ => None,
        };
        if prueba.tipo == Tipo::Decidir {
            let como = if de_voz.is_some() { decidir::Como::Motor } else { decidir::Como::Lenguaje { modelo: &nombre } };
            let x = decidir::pasar(&base, &como, prueba, inicio, &sigue, &|n| app.sandbox.paso(i, |p| p.hechos = n))?;
            return Ok(Pasada { tps: x.tps, en_grafica: en_grafica(), ..pasada(carga_s, x.frio_s, x.caliente_s, x.respuestas) });
        }
        if let Some((_, v)) = &de_voz {
            let x = voz::pasar(app, &base, v.as_deref(), prueba, inicio, &carpeta, &sigue, &|n| app.sandbox.paso(i, |p| p.hechos = n))?;
            return Ok(Pasada { tps: x.tps, ..pasada(carga_s, x.frio_s, x.caliente_s, x.respuestas) });
        }
        if prueba.tipo == Tipo::Embeddings {
            let x = embeddings::pasar(&base, &nombre, prueba, inicio, &sigue, &|n| app.sandbox.paso(i, |p| p.hechos = n))?;
            return Ok(Pasada { tps: x.tps, dimensiones: Some(x.dimensiones), en_grafica: en_grafica(), ..pasada(carga_s, x.frio_s, x.caliente_s, x.respuestas) });
        }
        let mut respuestas = Vec::new();
        let (mut frio_s, mut caliente_s) = (0.0, 0.0);
        for (n, t) in prueba.textos.iter().enumerate() {
            let imagenes = t.imagenes.iter().map(|i| Ok(std::fs::read(Carpetas::de(app).imagen(i)?)?)).collect::<Result<Vec<_>>>()?;
            let x = preguntar(&base, &nombre, prueba, &t.texto, &imagenes);
            if n == 0 {
                frio_s = inicio.elapsed().as_secs_f64();
                // La misma, ya cargado.
                if x.error.is_none() {
                    caliente_s = preguntar(&base, &nombre, prueba, &t.texto, &imagenes).total_s;
                }
            }
            ensure!(sigue(), "parado");
            respuestas.push(x);
            app.sandbox.paso(i, |p| p.hechos = n + 1);
        }
        if respuestas.iter().all(|r| r.error.is_some()) {
            bail!("no ha respondido a ninguno: {}", respuestas[0].error.as_deref().unwrap_or_default());
        }
        // La media, por el tiempo que ha estado escribiendo.
        let (tokens, s) = respuestas.iter().filter(|r| r.tps > 0.0).fold((0.0, 0.0), |(t, s), r| (t + f64::from(r.tokens), s + f64::from(r.tokens) / r.tps));
        Ok(Pasada {
            tps: if s > 0.0 { tokens / s } else { 0.0 },
            en_grafica: en_grafica(),
            ..pasada(carga_s, frio_s, caliente_s, respuestas)
        })
    })();
    vigia.acabado.store(true, Relaxed);
    let turno = hilo.join();
    // Primero se vacía la gráfica y luego se suelta el turno.
    drop(motor);
    drop(turno);
    // Las imágenes y los audios de una pasada que no ha acabado no son de nadie.
    if r.is_err() && carpeta.is_dir() {
        let _ = std::fs::remove_dir_all(&carpeta);
    }
    if vigia.cortado.load(Relaxed) && !parar.load(Relaxed) {
        return Ok(None);
    }
    let mut p = r?;
    (p.vram_mb, p.ram_mb, p.acompanado) = (vigia.vram.load(Relaxed), vigia.ram.load(Relaxed), vigia.acompanado.load(Relaxed));
    let _uno = app.sandbox.archivos.lock();
    Carpetas::de(app).guardar_pasada(&p).context("no se ha podido guardar el resultado")?;
    Ok(Some(()))
}

/// Mide lo que ocupa el modelo, y lo cierra si se para la prueba o si le quitan la gráfica.
fn vigilar(h: &AppHandle, v: &Vigia, motor: &Motor, turno: Option<&TurnoPropio>, parar: &AtomicBool) {
    let app = h.state::<App>();
    let mut medido: Option<Instant> = None;
    let mut pid = None;
    while !v.acabado.load(Relaxed) {
        let sin_turno = turno.is_some_and(|t| !t.activo());
        if sin_turno || parar.load(Relaxed) {
            v.cortado.store(sin_turno, Relaxed);
            motor.parar();
            return;
        }
        if turno.is_some() && app.reparto.con_leer(|a| a.activos().len() > 1) {
            v.acompanado.store(true, Relaxed);
        }
        if medido.is_none_or(|m| m.elapsed() >= Duration::from_secs(1)) {
            medido = Some(Instant::now());
            pid = pid.or_else(|| motor.pid());
            if let Some(p) = pid {
                if turno.is_some() {
                    app.reparto.registrar_pid(&app, CLIENTE, p);
                }
                let (vram, ram) = app.con_sondeo(|s, _, _| (s.arbol(p).iter().map(|x| s.vram(*x)).sum::<u64>(), s.ram_arbol(p)));
                v.vram.fetch_max(vram, Relaxed);
                v.ram.fetch_max(ram, Relaxed);
            }
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

/// La orden de un `llama-server` con ese GGUF.
fn llama(app: &App, prueba: &Prueba, modelo: &Modelo, donde: Donde, puerto: u16) -> Result<Command> {
    let gguf = app.raiz.raiz.join("Modelos").join(modelo.clave.strip_prefix("gguf:").context("ese modelo no se puede cargar")?);
    let llama = app.manifiestos().into_iter().find(|p| p.id == "llama-cpp").context("falta llama.cpp")?;
    let exe = llama.carpeta(&app.raiz).join("llama-server.exe");
    for f in [&exe, &gguf] {
        ensure!(f.is_file(), "falta {}", f.display());
    }
    trozos(&gguf).iter().for_each(|f| enfriar(f));
    let mut c = Command::new(&exe);
    c.arg("-m").arg(&gguf);
    c.args(["--jinja", "--load-mode", "none", "--parallel", "1", "--no-ui", "-lv", "4", "--host", "127.0.0.1", "--port", &puerto.to_string(), "-c", &prueba.ajustes.contexto.to_string()]);
    if prueba.tipo == Tipo::Texto && prueba.imagenes() > 0 {
        let ve = klab_core::modelos::mmproj_de(&gguf).context("le falta su mmproj, con lo que ve las imágenes")?;
        enfriar(&ve);
        c.arg("--mmproj").arg(ve);
    }
    if prueba.tipo == Tipo::Embeddings {
        // Un texto tiene que caber entero en una tanda: no se puede leer a trozos.
        let n = prueba.ajustes.contexto.to_string();
        c.args(["--embedding", "-b", &n, "-ub", &n]);
    }
    match donde {
        // Cuántas capas caben lo decide llama.cpp: todas, si puede.
        Donde::Grafica => c.args(["-fa", "on", "-ngl", "auto"]),
        Donde::Cpu => c.args(["--device", "none", "-ngl", "0"]),
    };
    Ok(c)
}

/// Lo que dice un audio (uno de `Pruebas\Audios`), con el motor que se elija: se abre, lo escribe y se cierra.
pub fn transcribir(app: &App, clave: &str, audio: &str, idioma: Option<&str>) -> Result<String> {
    ensure!(app.sandbox.ver().is_none_or(|m| m.fin.is_some()), "hay una prueba en marcha y le cambiaría los tiempos: espera a que acabe");
    let (m, _) = voz::Motor::de(app, clave)?;
    ensure!(m.transcribe_suelto(), "ese modelo no puede transcribirlo");
    let audio = std::fs::read(Carpetas::de(app).audio(audio)?)?;
    let puerto = std::net::TcpListener::bind("127.0.0.1:0")?.local_addr()?.port();
    let base = format!("http://127.0.0.1:{puerto}");
    let motor = Encendido(lanzar(app, m.orden(app, puerto, Donde::Cpu, false)?, "transcribir")?.0);
    esperar_carga(&motor.0, &base, None, "/estado", &Vigia::default())?;
    Ok(voz::transcribir(&base, &audio, idioma)?.0)
}

/// Lanza un motor nuestro, sin ventana y con lo que diga en `<registro>.log`. Devuelve también cuándo ha empezado.
fn lanzar(app: &App, mut c: Command, registro: &str) -> Result<(Arc<Motor>, Instant)> {
    let registro = app.datos.dir().join("consolas").join(format!("{registro}.log"));
    std::fs::create_dir_all(registro.parent().unwrap_or(&registro))?;
    let log = std::fs::File::create(&registro)?;
    c.stdin(Stdio::null()).stdout(log.try_clone()?).stderr(log).creation_flags(CREATE_NO_WINDOW);
    let inicio = Instant::now();
    let mut hijo = c.spawn().context("no se ha podido lanzar el motor")?;
    let trabajo = match atar(&hijo) {
        Ok(t) => t,
        Err(e) => {
            let _ = hijo.kill();
            return Err(e);
        }
    };
    let pid = hijo.id();
    Ok((Arc::new(Motor::Propio { hijo: Mutex::new(hijo), pid, registro, trabajo }), inicio))
}

/// `salud`: la dirección en la que dice que ya está.
fn esperar_carga(motor: &Motor, base: &str, swap: Option<&str>, salud: &str, vigia: &Vigia) -> Result<()> {
    if let Some(m) = swap {
        // Llama-Swap carga el modelo con cualquier petición a él, y responde cuando está listo.
        let r = agente().get(format!("{base}/upstream/{m}/v1/models")).call().context("Llama-Swap no ha cargado el modelo")?;
        ensure!(r.status().is_success(), "Llama-Swap no ha cargado el modelo ({})", r.status());
        return Ok(());
    }
    let Motor::Propio { hijo, registro, .. } = motor else { return Ok(()) };
    let a: ureq::Agent = ureq::Agent::config_builder().http_status_as_error(false).proxy(None).timeout_global(Some(Duration::from_secs(2))).build().into();
    let fin = Instant::now() + ESPERA_CARGA;
    while Instant::now() < fin {
        ensure!(!vigia.cortado.load(Relaxed), "parado");
        if hijo.lock().try_wait()?.is_some() {
            bail!("el motor se ha cerrado: {}", por_que(&leer_registro(registro)));
        }
        if a.get(format!("{base}{salud}")).call().is_ok_and(|r| r.status().is_success()) {
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    bail!("ha tardado demasiado en cargar")
}

// ---------- Una pregunta ----------

fn preguntar(base: &str, modelo: &str, p: &Prueba, texto: &str, imagenes: &[Vec<u8>]) -> Respuesta {
    let mut r = Respuesta::default();
    if let Err(e) = pedir(base, modelo, p, texto, imagenes, &mut r) {
        r.error = Some(format!("{e:#}"));
    }
    r
}

fn pedir(base: &str, modelo: &str, p: &Prueba, texto: &str, imagenes: &[Vec<u8>], r: &mut Respuesta) -> Result<()> {
    let mut mensajes = Vec::new();
    if !p.sistema.trim().is_empty() {
        mensajes.push(json!({ "role": "system", "content": p.sistema }));
    }
    let pregunta = p.prompt.replace(HUECO, texto);
    mensajes.push(if imagenes.is_empty() {
        json!({ "role": "user", "content": pregunta })
    } else {
        // Las imágenes delante, en su orden, y la pregunta al final.
        let url = |b: &Vec<u8>| format!("data:image/png;base64,{}", base64::Engine::encode(&base64::engine::general_purpose::STANDARD, b));
        let mut partes: Vec<Value> = imagenes.iter().map(|b| json!({ "type": "image_url", "image_url": { "url": url(b) } })).collect();
        partes.push(json!({ "type": "text", "text": pregunta }));
        json!({ "role": "user", "content": partes })
    });
    let a = &p.ajustes;
    let cuerpo = json!({
        "model": modelo,
        "messages": mensajes,
        "stream": true,
        "stream_options": { "include_usage": true },
        "temperature": a.temperatura,
        "seed": a.semilla,
        "max_tokens": a.max_tokens,
        // Cada texto, desde cero: sin aprovechar lo leído en el anterior.
        "cache_prompt": false,
        "chat_template_kwargs": { "enable_thinking": a.pensar },
    });
    conversar(base, &cuerpo, r)
}

/// Pide una respuesta de chat, que llega por trozos, y apunta lo que tarda.
pub fn conversar(base: &str, cuerpo: &Value, r: &mut Respuesta) -> Result<()> {
    let desde = Instant::now();
    let mut resp = agente().post(format!("{base}/v1/chat/completions")).send_json(cuerpo).context("no responde")?;
    if !resp.status().is_success() {
        let t = resp.body_mut().read_to_string().unwrap_or_default();
        let v: Value = serde_json::from_str(&t).unwrap_or_default();
        bail!("{}", v["error"]["message"].as_str().unwrap_or(&t).chars().take(300).collect::<String>());
    }
    let (mut lee, mut primero) = (Lector::default(), None);
    for linea in BufReader::new(resp.body_mut().as_reader()).lines() {
        let vacio = r.texto.is_empty();
        if lee.linea(&linea.context("se ha cortado la respuesta")?, r)? && primero.is_none() {
            primero = Some(Instant::now());
        }
        if vacio && !r.texto.is_empty() {
            r.primera_s = desde.elapsed().as_secs_f64();
        }
        if lee.acabada {
            break;
        }
    }
    ensure!(lee.acabada || lee.fin, "se ha cortado la respuesta");
    r.total_s = desde.elapsed().as_secs_f64();
    if r.tokens == 0 {
        r.tokens = lee.trozos;
    }
    // Entre el primer token y el último hay uno menos.
    let s = primero.map_or(0.0, |p| p.elapsed().as_secs_f64());
    if r.tokens > 1 && s > 0.0 {
        r.tps = f64::from(r.tokens - 1) / s;
    }
    r.texto = r.texto.trim().to_string();
    ensure!(!r.texto.is_empty(), "ha respondido vacío{}", if r.cortada { ": ha gastado todos los tokens pensando" } else { "" });
    Ok(())
}

/// Lee la respuesta según llega (`data: {...}`).
#[derive(Default)]
struct Lector {
    trozos: u32,
    fin: bool,
    acabada: bool,
}

impl Lector {
    /// Si la línea trae algo escrito, aunque sea pensando.
    fn linea(&mut self, linea: &str, r: &mut Respuesta) -> Result<bool> {
        let Some(d) = linea.strip_prefix("data:").map(str::trim) else { return Ok(false) };
        if d == "[DONE]" {
            self.acabada = true;
            return Ok(false);
        }
        let v: Value = serde_json::from_str(d).context("la respuesta no se entiende")?;
        if let Some(e) = v.get("error").filter(|e| !e.is_null()) {
            bail!("{}", e["message"].as_str().unwrap_or("ha dado un error"));
        }
        if let Some(n) = v["usage"]["completion_tokens"].as_u64() {
            r.tokens = n as u32;
        }
        let c = &v["choices"][0];
        if let Some(f) = c["finish_reason"].as_str() {
            self.fin = true;
            r.cortada = f == "length";
        }
        let de = |k: &str| c["delta"][k].as_str().filter(|t| !t.is_empty());
        let (texto, piensa) = (de("content"), de("reasoning_content"));
        if let Some(t) = texto {
            r.texto.push_str(t);
        }
        let algo = texto.is_some() || piensa.is_some();
        self.trozos += u32::from(algo);
        Ok(algo)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lee_una_respuesta_por_trozos() {
        let (mut l, mut r) = (Lector::default(), Respuesta::default());
        for x in [
            ": ping",
            "",
            r#"data: {"choices":[{"delta":{"role":"assistant","content":null}}]}"#,
            r#"data: {"choices":[{"delta":{"reasoning_content":"mmm"}}]}"#,
            r#"data: {"choices":[{"delta":{"content":"Ho"}}]}"#,
            r#"data: {"choices":[{"delta":{"content":"la"},"finish_reason":"length"}]}"#,
            r#"data: {"choices":[],"usage":{"completion_tokens":7}}"#,
            "data: [DONE]",
        ] {
            l.linea(x, &mut r).unwrap();
        }
        assert_eq!((r.texto.as_str(), r.tokens, r.cortada, l.trozos, l.acabada), ("Hola", 7, true, 3, true));
        assert!(l.linea(r#"data: {"error":{"message":"no cabe"}}"#, &mut r).is_err());
    }

    #[test]
    fn la_parte_en_la_grafica() {
        let t = "I load_tensors:   CPU_Mapped model buffer size =   250.00 MiB\nI load_tensors:        CUDA0 model buffer size =   700.00 MiB\nI load_tensors:    CUDA_Host model buffer size =    50.00 MiB\nI x: CUDA0 compute buffer size = 99.00 MiB";
        assert_eq!(en_grafica(t), Some(70));
        assert_eq!(en_grafica(&format!("I x: will leave 5020 >= 1024 MiB of free device memory, no changes needed\n{t}")), Some(100));
        assert_eq!(en_grafica("nada"), None);
    }

    #[test]
    fn el_primer_error_del_motor() {
        assert_eq!(por_que("0.01.2 I srv cargando\n0.01.3 E gguf_init: invalid magic\n0.01.4 E srv exiting due to error\n"), "gguf_init: invalid magic");
        assert_eq!(por_que("una\ndos\n\n"), "dos");
        assert_eq!(por_que(""), "no ha dicho por qué");
    }

    #[test]
    fn los_trozos_de_un_gguf() {
        let t = tempfile::tempdir().unwrap();
        for f in ["q-00001-of-00002.gguf", "q-00002-of-00002.gguf", "otro.gguf"] {
            std::fs::write(t.path().join(f), "x").unwrap();
        }
        assert_eq!(trozos(&t.path().join("q-00001-of-00002.gguf")).len(), 2);
        assert_eq!(trozos(&t.path().join("otro.gguf")).len(), 1);
    }
}
