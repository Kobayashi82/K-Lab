//! Las notificaciones de Windows: lo que acaba (descargas, actualizaciones y pruebas del Sandbox), los programas que no arrancan,
//! los que llevan un rato esperando la gráfica y, una vez al día, lo que ha salido nuevo. Solo cuando no se está mirando K-Lab, que
//! ya avisa dentro de su ventana, y nunca con un juego abierto: esperan a que se cierre. Al pulsarlas se abre K-Lab por donde toca.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::Path;
use std::time::{Duration, Instant};

use anyhow::{Context, Result};
use klab_core::{apunta, guardado};
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tauri::{AppHandle, Manager};
use windows::Data::Xml::Dom::XmlDocument;
use windows::Foundation::TypedEventHandler;
use windows::UI::Notifications::{ToastNotification, ToastNotificationManager};
use windows::core::{HSTRING, IInspectable};

use crate::{App, actualizar::Trabajo, novedades::ahora};

/// Con lo que Windows sabe de quién es una notificación.
const ID: &str = "Kobayashi82.K-Lab";
const MIRAR: Duration = Duration::from_secs(2);
/// Lo nuevo se mira cada tanto y se dice como mucho una vez al día.
const MIRAR_NUEVO: Duration = Duration::from_secs(300);
const UN_DIA_S: f64 = 20.0 * 3600.0;
/// Las pruebas más cortas no dan tiempo a irse a otra cosa.
const PRUEBA_LARGA_S: f64 = 15.0;

/// Cuáles se quieren.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Cuales {
    /// Descargas y actualizaciones que acaban.
    pub acaban: bool,
    /// Modelos nuevos y actualizaciones que hay.
    pub nuevo: bool,
    pub sandbox: bool,
    /// Programas que no arrancan.
    pub arranque: bool,
    /// Programas que esperan demasiado la gráfica.
    pub turnos: bool,
}

impl Default for Cuales {
    fn default() -> Self {
        Cuales { acaban: true, nuevo: true, sandbox: true, arranque: true, turnos: true }
    }
}

#[derive(Clone, Debug, PartialEq)]
struct Aviso {
    titulo: String,
    texto: String,
    /// La página de K-Lab a la que lleva.
    destino: String,
}

// ---------- Qué se dice ----------

/// Cómo ha acabado un trabajo. Nada, si lo ha parado el usuario: ya lo sabe.
fn de_trabajo(id: &str, t: &Trabajo) -> Option<Aviso> {
    if !t.bien && t.mensaje.starts_with("la has parado") {
        return None;
    }
    let de_modelo = id.starts_with("modelo:");
    let titulo = match (t.que.strip_prefix("Descargar "), t.bien) {
        (Some(n), true) => format!("{n}, descargado"),
        (Some(n), false) => format!("No se ha podido descargar {n}"),
        (None, true) => t.que.clone(),
        (None, false) => format!("{}: no ha podido ser", t.que),
    };
    let mut c = t.mensaje.chars();
    let texto = c.next().map_or(String::new(), |p| p.to_uppercase().chain(c).collect());
    Some(Aviso { titulo, texto, destino: if de_modelo { "#/descargas".into() } else { format!("#/resumen?p={id}") } })
}

/// Lo que hay nuevo en la foto de K-Lab: de qué es cada cosa, para no repetirla, y su nombre. Modelos y actualizaciones.
fn nuevo(foto: &Value) -> (BTreeMap<String, String>, BTreeMap<String, String>) {
    let txt = |v: &Value, k: &str| v[k].as_str().unwrap_or_default().to_string();
    let lista = |v: &Value| v.as_array().cloned().unwrap_or_default();
    let modelos = lista(&foto["modelos"]["sustitutos"]).iter().map(|s| (format!("modelo:{}", txt(s, "nuevo")), txt(s, "nuevo").rsplit('/').next().unwrap_or_default().to_string())).collect();
    let mut act: BTreeMap<String, String> = lista(&foto["modelos"]["nuevas"]).iter().map(|n| (format!("archivos:{}@{}", txt(n, "repo"), txt(n, "commit")), txt(n, "nombre"))).collect();
    for p in lista(&foto["programas"]) {
        let n = &p["nuevo"];
        if n["avisar"] == true {
            act.insert(format!("programa:{}@{}", txt(&p, "id"), txt(n, "ultima")), txt(&p, "nombre"));
        }
        if let Some(k) = n["nodos"].as_u64().filter(|k| *k > 0) {
            act.insert(format!("nodos:{}:{k}", txt(&p, "id")), format!("{k} {} de {}", if k == 1 { "nodo" } else { "nodos" }, txt(&p, "nombre")));
        }
    }
    (modelos, act)
}

/// Lo que ya se ha dicho, y cuándo fue la última vez.
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Dicho {
    cuando: f64,
    que: BTreeSet<String>,
}

/// Los nodos no se nombran, se cuentan: si ahora hay menos que cuando se dijo, los que quedan ya estaban dichos. Dice si ha
/// cambiado algo.
fn con_menos_nodos(foto: &Value, dicho: &mut Dicho) -> bool {
    let antes = dicho.que.clone();
    for p in foto["programas"].as_array().into_iter().flatten() {
        // Sin el dato no se sabe: se queda como estaba.
        let (Some(id), Some(hay)) = (p["id"].as_str(), p["nuevo"]["nodos"].as_u64()) else { continue };
        let suyos = format!("nodos:{id}:");
        let Some(eran) = antes.iter().filter_map(|k| k.strip_prefix(&suyos)?.parse::<u64>().ok()).max().filter(|n| *n > hay) else { continue };
        dicho.que.remove(&format!("{suyos}{eran}"));
        if hay > 0 {
            dicho.que.insert(format!("{suyos}{hay}"));
        }
    }
    dicho.que != antes
}

/// La notificación de lo nuevo, con lo que no se había dicho. `dicho` queda al día si hay algo que decir.
fn resumen(foto: &Value, dicho: &mut Dicho, hora: f64) -> Option<Aviso> {
    let (modelos, act) = nuevo(foto);
    if hora - dicho.cuando < UN_DIA_S {
        return None;
    }
    let faltan = |m: &BTreeMap<String, String>| m.iter().filter(|(k, _)| !dicho.que.contains(*k)).map(|(_, n)| n.clone()).collect::<Vec<_>>();
    let (m, a) = (faltan(&modelos), faltan(&act));
    if m.is_empty() && a.is_empty() {
        return None;
    }
    let titulo = match (m.is_empty(), a.is_empty()) {
        (false, true) => "Modelos nuevos",
        (true, false) => "Hay actualizaciones",
        _ => "Modelos nuevos y actualizaciones",
    };
    let linea = |que: &str, l: &[String]| (!l.is_empty()).then(|| format!("{que}{}", juntar(l)));
    let (dos, uno) = (!m.is_empty() && !a.is_empty(), "");
    let texto = [linea(if dos { "Modelos: " } else { uno }, &m), linea(if dos { "Actualizaciones: " } else { uno }, &a)].into_iter().flatten().collect::<Vec<_>>().join("\n");
    // Solo lo que sigue ahí: lo que ya no está no hace falta recordarlo.
    *dicho = Dicho { cuando: hora, que: modelos.into_keys().chain(act.into_keys()).collect() };
    Some(Aviso { titulo: titulo.into(), texto, destino: "#/resumen".into() })
}

fn juntar(l: &[String]) -> String {
    const CABEN: usize = 4;
    let resto = l.len().saturating_sub(CABEN);
    let mut t = l.iter().take(CABEN).cloned().collect::<Vec<_>>().join(", ");
    if resto > 0 {
        t += &format!(" y {resto} más");
    }
    t
}

/// Lo que se ha juntado mientras no se podía molestar, en una sola.
fn en_una(mut l: Vec<Aviso>) -> Option<Aviso> {
    match l.len() {
        0 | 1 => l.pop(),
        _ => Some(Aviso { titulo: "Mientras jugabas".into(), texto: juntar(&l.iter().map(|a| a.titulo.clone()).collect::<Vec<_>>()), destino: "#/resumen".into() }),
    }
}

// ---------- Los que no arrancan ----------

/// Lo que se mira a un programa recién abierto, y lo que puede tardar en dar señales de vida.
const ARRANCANDO: Duration = Duration::from_secs(45);
const SIN_SENALES: Duration = Duration::from_secs(20);

/// Los que se ha mandado cerrar: si dejan de estar, es por eso.
static CERRADOS: Mutex<Option<HashMap<String, Instant>>> = Mutex::new(None);
/// Lo que espera a que lo recoja `vigilar`, con el programa de cada uno.
static NO_ARRANCAN: Mutex<Vec<(String, Aviso)>> = Mutex::new(Vec::new());

/// Uno que no arrancó la última vez, para los avisos del Resumen: hasta que arranque o se quite.
#[derive(Clone, serde::Serialize)]
pub struct Caido {
    pub id: String,
    pub texto: String,
    pub cuando: f64,
}

static CAIDOS: Mutex<Vec<Caido>> = Mutex::new(Vec::new());

/// Los que siguen sin arrancar. `encendido`: los que están en marcha ya no cuentan.
pub fn caidos(encendido: impl Fn(&str) -> bool) -> Vec<Caido> {
    let mut l = CAIDOS.lock();
    l.retain(|c| !encendido(&c.id));
    l.clone()
}

pub fn olvidar_caido(id: &str) {
    CAIDOS.lock().retain(|c| c.id != id);
}

pub fn se_cierra(id: &str) {
    CERRADOS.lock().get_or_insert_default().insert(id.into(), Instant::now());
}

/// Cómo va un programa recién abierto, cada vez que se mira. `Some`: ya se sabe que no arranca.
fn como_arranca(visto: &mut Option<Duration>, vivo: bool, lleva: Duration) -> Option<String> {
    match (vivo, *visto) {
        (true, _) => {
            *visto = Some(lleva);
            None
        }
        (false, Some(v)) => Some(if v.as_secs() < 2 { "Se ha cerrado nada más abrirse.".into() } else { format!("Se ha cerrado a los {} s de abrirse.", v.as_secs()) }),
        (false, None) => (lleva >= SIN_SENALES).then(|| "No ha dado señales de vida.".into()),
    }
}

/// Se acaba de abrir un programa: si se cae enseguida, se dice.
pub fn ver_si_arranca(app: &AppHandle, p: &klab_core::Programa) {
    let (app, p, inicio) = (app.clone(), p.clone(), Instant::now());
    std::thread::spawn(move || {
        let st = app.state::<App>();
        let mut visto = None;
        while inicio.elapsed() < ARRANCANDO {
            std::thread::sleep(Duration::from_secs(1));
            let vivo = st.estado_de(&p).encendido;
            if CERRADOS.lock().as_ref().and_then(|c| c.get(&p.id)).is_some_and(|t| *t >= inicio) {
                return;
            }
            if let Some(m) = como_arranca(&mut visto, vivo, inicio.elapsed()) {
                return no_arranca(&st, &p, m);
            }
        }
    });
}

pub fn no_arranca(st: &App, p: &klab_core::Programa, motivo: String) {
    let ultima = st.registros(p).into_iter().find(|r| r.consola && r.existe).and_then(|r| std::fs::read(r.ruta).ok()).and_then(|b| ultima_linea(&String::from_utf8_lossy(&b)));
    let texto = ultima.map_or(motivo.clone(), |u| format!("{motivo}\n{u}"));
    olvidar_caido(&p.id);
    CAIDOS.lock().push(Caido { id: p.id.clone(), texto: texto.clone(), cuando: ahora() });
    let mut l = NO_ARRANCAN.lock();
    if l.iter().any(|x| x.0 == p.id) {
        return;
    }
    l.push((p.id.clone(), Aviso { titulo: format!("{} no ha arrancado", p.nombre), texto, destino: format!("#/resumen?p={}", p.id) }));
}

/// Lo último que ha dicho un programa en su consola: suele ser por qué se ha caído. Sin colores ni lo que escribe K-Lab.
fn ultima_linea(log: &str) -> Option<String> {
    static COLOR: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| regex::Regex::new("\u{1b}\\[[0-9;]*[A-Za-z]").expect("un patrón fijo"));
    log.lines().rev().map(|l| COLOR.replace_all(l, "").trim().to_string()).find(|l| !l.is_empty()).filter(|l| !l.starts_with("── K-Lab")).map(|l| l.chars().take(160).collect())
}

// ---------- Vigilar ----------

/// Lo que se espera la gráfica antes de decirlo.
pub const ESPERA_LARGA_S: f64 = 180.0;

pub fn vigilar(app: AppHandle) {
    if !crate::copia_de_pruebas()
        && let Err(e) = registrar(&app)
    {
        apunta!("no se han podido preparar las notificaciones: {e:#}");
    }
    std::thread::spawn(move || {
        let (mut en_marcha, mut prueba, mut espera) = (BTreeSet::new(), None::<f64>, Vec::new());
        let (mut mirado, mut esperando) = (Instant::now(), BTreeSet::new());
        loop {
            std::thread::sleep(MIRAR);
            crate::aguantar(|| {
                let st = app.state::<App>();
                let cuales = st.datos.preferencias().notificaciones;
                for (id, t) in st.trabajos.todos() {
                    if t.fin.is_none() {
                        en_marcha.insert(id);
                    } else if en_marcha.remove(&id) && cuales.acaban {
                        espera.extend(de_trabajo(&id, &t));
                    }
                }
                match st.sandbox.como_va() {
                    Some(v) if v.fin.is_none() => prueba = Some(v.inicio),
                    Some(v) if prueba.take() == Some(v.inicio) && cuales.sandbox && !v.parada && v.fin.is_some_and(|f| f - v.inicio >= PRUEBA_LARGA_S) => {
                        let bien = if v.bien == 1 { "1 modelo probado".into() } else { format!("{} modelos probados", v.bien) };
                        let mal = if v.mal > 0 { format!(" · {} no ha{} podido", v.mal, if v.mal == 1 { "" } else { "n" }) } else { String::new() };
                        espera.push(Aviso { titulo: format!("«{}» ha terminado", v.nombre), texto: bien + &mal, destino: format!("#/sandbox/{}", v.prueba) });
                    }
                    _ => {}
                }
                let caidos = std::mem::take(&mut *NO_ARRANCAN.lock());
                if cuales.arranque {
                    espera.extend(caidos.into_iter().map(|x| x.1));
                }
                let (juego, mira) = (st.reparto.con_leer(|a| a.bloqueo.juego), mirando(&app));
                if mira {
                    // Dentro de K-Lab ya se ve.
                    espera.clear();
                }
                if !juego && !mira && mirado.elapsed() >= MIRAR_NUEVO {
                    mirado = Instant::now();
                    espera.extend(lo_nuevo(&st, cuales.nuevo));
                }
                // Con un juego no se guarda: cuando se cierre, ya no estará esperando.
                let cola = if juego { Vec::new() } else { st.reparto.con_leer(|a| a.llevan_esperando(ESPERA_LARGA_S)) };
                for (id, cliente) in cola {
                    if esperando.insert(id) && cuales.turnos && !mira {
                        let nombre = st.programa(&cliente).map_or(cliente.clone(), |p| p.nombre);
                        espera.push(Aviso { titulo: format!("{nombre} lleva {} minutos esperando la gráfica", (ESPERA_LARGA_S / 60.0) as u32), texto: st.reparto.por_que_espera(&cliente), destino: "#/rendimiento".into() });
                    }
                }
                if !juego && let Some(a) = en_una(std::mem::take(&mut espera)) {
                    enviar(&app, a);
                }
            });
        }
    });
}

fn lo_nuevo(st: &App, se_quiere: bool) -> Option<Aviso> {
    let f = st.datos.dir().join("notificaciones.json");
    let mut dicho: Dicho = guardado::leer(&f);
    let foto = serde_json::to_value(st.foto()).ok()?;
    let estrena = dicho.cuando == 0.0 && dicho.que.is_empty();
    let menos = con_menos_nodos(&foto, &mut dicho);
    let a = resumen(&foto, &mut dicho, ahora());
    if (a.is_some() || estrena || menos)
        && let Err(e) = guardado::escribir(&f, &dicho)
    {
        apunta!("no se ha podido apuntar lo notificado: {e:#}");
        return None;
    }
    // La primera vez, lo que ya había no es nuevo; y si no se quieren, se da por dicho.
    a.filter(|_| !estrena && se_quiere)
}

/// Si el usuario tiene K-Lab delante.
fn mirando(app: &AppHandle) -> bool {
    app.get_webview_window("main").is_some_and(|w| w.is_focused().unwrap_or(false) && w.is_visible().unwrap_or(false))
}

// ---------- Enviarlas ----------

/// Sin instalador no hay acceso directo, que es de donde Windows saca el nombre y el icono: se apuntan en el registro.
fn registrar(app: &AppHandle) -> Result<()> {
    let icono = app.state::<App>().datos.dir().join("notificacion.png");
    std::fs::create_dir_all(icono.parent().unwrap_or(Path::new(".")))?;
    std::fs::write(&icono, include_bytes!("../icons/128x128.png"))?;
    let (k, _) = winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER).create_subkey(format!(r"Software\Classes\AppUserModelId\{ID}"))?;
    k.set_value("DisplayName", &"K-Lab")?;
    k.set_value("IconUri", &icono.display().to_string())?;
    Ok(())
}

/// Las últimas: si se sueltan, Windows deja de decir que se han pulsado.
static VIVAS: Mutex<Vec<ToastNotification>> = Mutex::new(Vec::new());

fn enviar(app: &AppHandle, a: Aviso) {
    // Una copia de pruebas no molesta: lo apunta.
    if crate::copia_de_pruebas() {
        use std::io::Write;
        let f = app.state::<App>().datos.dir().join("notificaciones.log");
        let _ = std::fs::OpenOptions::new().create(true).append(true).open(f).and_then(|mut f| writeln!(f, "{} | {} | {}", a.titulo, a.texto.replace('\n', " / "), a.destino));
        return;
    }
    if let Err(e) = toast(app, &a) {
        apunta!("no se ha podido notificar «{}»: {e:#}", a.titulo);
    }
}

fn xml(a: &Aviso) -> String {
    let e = |s: &str| s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;").chars().filter(|c| *c == '\n' || !c.is_control()).take(300).collect::<String>();
    format!("<toast><visual><binding template=\"ToastGeneric\"><text>{}</text><text>{}</text></binding></visual></toast>", e(&a.titulo), e(&a.texto))
}

fn toast(app: &AppHandle, a: &Aviso) -> Result<()> {
    let doc = XmlDocument::new()?;
    doc.LoadXml(&HSTRING::from(xml(a)))?;
    let t = ToastNotification::CreateToastNotification(&doc)?;
    let (h, destino) = (app.clone(), a.destino.clone());
    t.Activated(&TypedEventHandler::<ToastNotification, IInspectable>::new(move |_, _| {
        let (h, destino) = (h.clone(), destino.clone());
        let otro = h.clone();
        // Las ventanas se tocan en el hilo principal.
        let _ = h.run_on_main_thread(move || crate::mostrar_en(&otro, &destino));
        Ok(())
    }))?;
    ToastNotificationManager::CreateToastNotifierWithId(&HSTRING::from(ID))?.Show(&t).context("Windows no la ha aceptado")?;
    let mut v = VIVAS.lock();
    if v.len() >= 20 {
        v.remove(0);
    }
    v.push(t);
    Ok(())
}

/// La respuesta a un comando, que no tiene ventana en la que decirla: sale siempre.
pub fn decir(app: &AppHandle, titulo: &str, texto: &str) {
    enviar(app, Aviso { titulo: titulo.into(), texto: texto.into(), destino: "#/resumen".into() });
}

/// Una de prueba, desde Ajustes.
pub fn probar(app: &AppHandle) -> Result<()> {
    let a = Aviso { titulo: "Así avisa K-Lab".into(), texto: "Pulsa aquí para volver a los ajustes.".into(), destino: "#/ajustes".into() };
    if crate::copia_de_pruebas() {
        enviar(app, a);
        return Ok(());
    }
    toast(app, &a)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn trabajo(que: &str, bien: bool, mensaje: &str) -> Trabajo {
        Trabajo { que: que.into(), paso: String::new(), progreso: None, inicio: 0.0, fin: Some(1.0), bien, mensaje: mensaje.into() }
    }

    #[test]
    fn como_acaba_un_trabajo() {
        let a = de_trabajo("modelo:x", &trabajo("Descargar Hy-MT3", true, "descargado en Texto")).unwrap();
        assert_eq!((a.titulo.as_str(), a.texto.as_str(), a.destino.as_str()), ("Hy-MT3, descargado", "Descargado en Texto", "#/descargas"));
        let a = de_trabajo("comfyui", &trabajo("Actualizar ComfyUI", false, "sin red")).unwrap();
        assert_eq!((a.titulo.as_str(), a.destino.as_str()), ("Actualizar ComfyUI: no ha podido ser", "#/resumen?p=comfyui"));
        assert_eq!(de_trabajo("modelo:x", &trabajo("Descargar X", false, "la has parado: se guarda")), None);
    }

    #[test]
    fn cuando_no_arranca() {
        let s = Duration::from_secs;
        let mut v = None;
        assert_eq!(como_arranca(&mut v, false, s(3)), None);
        assert_eq!(como_arranca(&mut v, true, s(5)), None);
        assert_eq!(como_arranca(&mut v, false, s(6)).unwrap(), "Se ha cerrado a los 5 s de abrirse.");
        assert_eq!(como_arranca(&mut None, false, s(20)).unwrap(), "No ha dado señales de vida.");
        assert_eq!(ultima_linea("a\n\u{1b}[31mOSError: ocupado\u{1b}[0m\n\n").as_deref(), Some("OSError: ocupado"));
        assert_eq!(ultima_linea("\u{1b}[2m── K-Lab arranca «x»: y\u{1b}[0m\n"), None);
    }

    #[test]
    fn lo_nuevo_una_vez_al_dia() {
        let foto = |nuevo: &[&str], ultima: &str| {
            json!({ "modelos": { "sustitutos": nuevo.iter().map(|n| json!({ "nuevo": n })).collect::<Vec<_>>(), "nuevas": [] },
                "programas": [{ "id": "c", "nombre": "ComfyUI", "nuevo": { "avisar": true, "ultima": ultima, "nodos": 0 } }, { "id": "s", "nombre": "S", "nuevo": null }] })
        };
        let mut d = Dicho::default();
        let a = resumen(&foto(&["a/Uno"], "1"), &mut d, 1e6).unwrap();
        assert_eq!((a.titulo.as_str(), a.texto.as_str()), ("Modelos nuevos y actualizaciones", "Modelos: Uno\nActualizaciones: ComfyUI"));
        // Lo mismo no se repite; lo nuevo, al día siguiente, y solo lo nuevo.
        assert_eq!(resumen(&foto(&["a/Uno", "a/Dos"], "1"), &mut d, 1e6 + 3600.0), None);
        let a = resumen(&foto(&["a/Uno", "a/Dos"], "1"), &mut d, 1e6 + 90_000.0).unwrap();
        assert_eq!((a.titulo.as_str(), a.texto.as_str()), ("Modelos nuevos", "Dos"));
        assert_eq!(resumen(&foto(&["a/Uno", "a/Dos"], "1"), &mut d, 1e6 + 9e5), None);
        assert_eq!(resumen(&foto(&[], "2"), &mut d, 1e6 + 9e5).unwrap().titulo, "Hay actualizaciones");
    }

    #[test]
    fn menos_nodos_no_es_nuevo() {
        let foto = |n: Value| json!({ "modelos": { "sustitutos": [], "nuevas": [] }, "programas": [{ "id": "c", "nombre": "ComfyUI", "nuevo": { "avisar": false, "nodos": n } }] });
        let mut d = Dicho::default();
        assert_eq!(resumen(&foto(json!(3)), &mut d, 1e6).unwrap().texto, "3 nodos de ComfyUI");
        assert!(!con_menos_nodos(&foto(Value::Null), &mut d) && !con_menos_nodos(&foto(json!(3)), &mut d));
        assert!(con_menos_nodos(&foto(json!(2)), &mut d));
        assert_eq!(resumen(&foto(json!(2)), &mut d, 2e6), None);
        assert_eq!(resumen(&foto(json!(4)), &mut d, 2e6).unwrap().texto, "4 nodos de ComfyUI");
        // Actualizados todos, el siguiente vuelve a ser nuevo.
        assert!(con_menos_nodos(&foto(json!(0)), &mut d) && d.que.is_empty());
        assert!(resumen(&foto(json!(1)), &mut d, 3e6).is_some());
    }

    #[test]
    fn se_juntan_y_se_escapan() {
        let a = |t: &str| Aviso { titulo: t.into(), texto: "x".into(), destino: "#/x".into() };
        assert_eq!(en_una(vec![]), None);
        assert_eq!(en_una(vec![a("uno")]).unwrap().titulo, "uno");
        assert_eq!(en_una(vec![a("uno"), a("dos")]).unwrap().texto, "uno, dos");
        assert_eq!(juntar(&["a", "b", "c", "d", "e", "f"].map(String::from)), "a, b, c, d y 2 más");
        let x = xml(&a("<b> & \"c\""));
        assert!(x.contains("&lt;b&gt; &amp; &quot;c&quot;"));
        XmlDocument::new().unwrap().LoadXml(&HSTRING::from(x)).unwrap();
    }
}
