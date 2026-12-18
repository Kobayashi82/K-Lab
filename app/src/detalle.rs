//! Lo que tarda en saberse de un programa (versión, dependencias y disco) y la lista de modelos. Se calcula cuando se
//! pide y se recuerda: la versión y las dependencias, unos minutos en memoria; el disco, en `datos\disco.json`, y se
//! vuelve a medir en segundo plano si es de hace más de un día.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use klab_core::{
    Programa, Raiz, dependencias,
    disco::{self, Medida},
    modelos::{self, Modelo},
    version::{self, Instalada},
};
use serde::Serialize;
use tauri::{AppHandle, Manager};

const DURA: Duration = Duration::from_secs(300);
const DISCO_VIEJO_S: f64 = 86400.0;

#[derive(Clone, Serialize)]
struct Fijo {
    version: Option<Instalada>,
    /// Por qué no se sabe la versión, si el manifiesto dice cómo y ha fallado.
    version_error: Option<String>,
    entornos: Vec<dependencias::Entorno>,
}

#[derive(Serialize)]
pub struct Detalle {
    #[serde(flatten)]
    fijo: Fijo,
    disco: Option<Medida>,
    /// Se está midiendo ahora.
    midiendo: bool,
}

#[derive(Default)]
pub struct Detalles {
    fijos: Mutex<BTreeMap<String, (Instant, Fijo)>>,
    modelos: Mutex<Option<(Instant, Vec<Modelo>)>>,
    midiendo: Mutex<BTreeSet<String>>,
    /// Las mediciones van de una en una: dos a la vez solo se estorban en el disco.
    turno: Mutex<()>,
    archivo: Mutex<()>,
}

fn ahora() -> f64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64())
}

fn medidas(datos: &Path) -> BTreeMap<String, Medida> {
    std::fs::read(datos.join("disco.json")).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

impl Detalles {
    fn fijo(&self, p: &Programa, r: &Raiz, de_nuevo: bool) -> Fijo {
        if !de_nuevo
            && let Some((t, f)) = self.fijos.lock().unwrap().get(&p.id)
            && t.elapsed() < DURA
        {
            return f.clone();
        }
        let entornos = dependencias::entornos(p, r);
        let (version, version_error) = match version::instalada(p, r, &entornos) {
            Ok(v) => (v, None),
            Err(e) => (None, Some(format!("{e:#}"))),
        };
        let f = Fijo { version, version_error, entornos };
        self.fijos.lock().unwrap().insert(p.id.clone(), (Instant::now(), f.clone()));
        f
    }

    pub fn version(&self, p: &Programa, r: &Raiz, de_nuevo: bool) -> Option<Instalada> {
        self.fijo(p, r, de_nuevo).version
    }

    /// Con `de_nuevo`, se vuelve a mirar todo y a medir el disco.
    pub fn de(&self, app: &AppHandle, p: &Programa, r: &Raiz, datos: &Path, de_nuevo: bool) -> Detalle {
        let disco = medidas(datos).remove(&p.id);
        if de_nuevo || disco.as_ref().is_none_or(|d| ahora() - d.cuando > DISCO_VIEJO_S) {
            self.medir(app, p.clone());
        }
        let fijo = self.fijo(p, r, de_nuevo);
        Detalle { fijo, disco, midiendo: self.midiendo.lock().unwrap().contains(&p.id) }
    }

    fn medir(&self, app: &AppHandle, p: Programa) {
        if !self.midiendo.lock().unwrap().insert(p.id.clone()) {
            return;
        }
        let app = app.clone();
        std::thread::spawn(move || {
            let st = app.state::<crate::App>();
            let d = &st.detalles;
            {
                let _turno = d.turno.lock().unwrap();
                let m = Medida { partes: disco::medir(&p, &st.raiz), cuando: ahora() };
                let _archivo = d.archivo.lock().unwrap();
                let dir = st.datos.dir();
                let mut todas = medidas(dir);
                todas.insert(p.id.clone(), m);
                let guardar = || -> anyhow::Result<()> {
                    std::fs::create_dir_all(dir)?;
                    let tmp = dir.join("disco.json.tmp");
                    std::fs::write(&tmp, serde_json::to_string(&todas)?)?;
                    std::fs::rename(&tmp, dir.join("disco.json"))?;
                    Ok(())
                };
                if let Err(e) = guardar() {
                    eprintln!("no se pudo guardar lo medido de {}: {e:#}", p.id);
                }
            }
            d.midiendo.lock().unwrap().remove(&p.id);
        });
    }

    pub fn modelos(&self, programas: &[Programa], r: &Raiz, de_nuevo: bool) -> Vec<Modelo> {
        let mut m = self.modelos.lock().unwrap();
        match &*m {
            Some((t, v)) if !de_nuevo && t.elapsed() < DURA => v.clone(),
            _ => {
                let v = modelos::todos(programas, r);
                *m = Some((Instant::now(), v.clone()));
                v
            }
        }
    }

    /// Los manifiestos han cambiado, o una configuración: lo recordado ya no vale.
    pub fn olvidar(&self) {
        self.fijos.lock().unwrap().clear();
        *self.modelos.lock().unwrap() = None;
    }
}

/// Dónde se guardan las copias de un archivo de configuración: `datos\copias\<id>\<archivo>`.
pub fn copias(datos: &Path, id: &str, ruta: &str) -> PathBuf {
    datos.join("copias").join(id).join(ruta.replace(['\\', '/', ':'], "_"))
}

/// `2026-12-18 22.31.05`, la hora de aquí: el nombre de las copias.
pub fn fecha() -> String {
    // SAFETY: solo lee el reloj.
    let t = unsafe { windows::Win32::System::SystemInformation::GetLocalTime() };
    format!("{}-{:02}-{:02} {:02}.{:02}.{:02}", t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond)
}
