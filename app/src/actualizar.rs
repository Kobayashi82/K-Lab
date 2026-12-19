//! Actualizar desde K-Lab: un programa (con su propio actualizador), los nodos de ComfyUI o paquetes sueltos de Python,
//! y volver a lo que había. Siempre igual: se cierra el programa si hace falta, se guarda una copia, se actualiza con la
//! salida en su registro «Actualización», se comprueba y se vuelve a arrancar si estaba en marcha.
//!
//! Va de una en una: dos a la vez se pelearían por la conexión y el disco.

use std::collections::BTreeMap;
use std::io::Write;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail, ensure};
use klab_core::{
    Programa, Raiz,
    dependencias::{self, Entorno},
    manifiesto::Version,
    version,
};
use serde::{Deserialize, Serialize};
use serde_json::json;
use tauri::{AppHandle, Manager};

use crate::{
    App, acciones,
    novedades::{self, Nodo, Que, ahora},
};

/// Lo que se pide. Los nombres se comprueban contra lo que se vio al mirar las novedades.
#[derive(Clone, Deserialize)]
#[serde(tag = "que", rename_all = "snake_case")]
pub enum Pedido {
    Programa,
    Nodos { nombres: Vec<String> },
    Paquetes { entorno: String, nombres: Vec<String> },
    /// El programa, a la versión de antes de la última actualización.
    Volver,
    VolverNodo { nombre: String },
}

#[derive(Clone, Serialize)]
pub struct Trabajo {
    pub que: String,
    pub paso: String,
    /// Lo que lleva, si está bajando algo y se sabe lo que ocupa.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub progreso: Option<Progreso>,
    pub inicio: f64,
    pub fin: Option<f64>,
    pub bien: bool,
    pub mensaje: String,
}

/// En bytes, y en bytes por segundo.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct Progreso {
    pub hecho: u64,
    pub total: u64,
    pub velocidad: u64,
}

#[derive(Default)]
pub struct Trabajos {
    mapa: Mutex<BTreeMap<String, Trabajo>>,
    /// El proceso en marcha (de qué programa) y si se ha pedido parar.
    proceso: Mutex<Option<(String, u32)>>,
    parar: Mutex<Vec<String>>,
    turno: Mutex<()>,
}

/// Lo que había antes de actualizar un programa.
#[derive(Clone, Serialize, Deserialize)]
pub struct Copia {
    pub version: String,
    pub cuando: f64,
    commit: Option<String>,
    /// Las rutas de `actualizar.copia`, en el orden de sus carpetas (`archivos\0`, `archivos\1`...).
    archivos: Vec<String>,
    paquetes: BTreeMap<String, BTreeMap<String, String>>,
}

fn dir_copia(datos: &Path, id: &str) -> PathBuf {
    datos.join("copias").join(id).join("_version")
}

fn dir_nodo(datos: &Path, id: &str, nodo: &str) -> PathBuf {
    datos.join("copias").join(id).join("_nodos").join(nodo)
}

pub fn copia_de(datos: &Path, id: &str) -> Option<Copia> {
    serde_json::from_slice(&std::fs::read(dir_copia(datos, id).join("copia.json")).ok()?).ok()
}

/// Los nodos de los que se guarda la versión anterior.
pub fn nodos_con_copia(datos: &Path, id: &str) -> Vec<String> {
    std::fs::read_dir(datos.join("copias").join(id).join("_nodos")).into_iter().flatten().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).filter(|n| !n.ends_with(".tmp")).collect()
}

pub fn registro(datos: &Path, id: &str) -> PathBuf {
    datos.join("consolas").join(format!("{id}.actualizar.log"))
}

// ---------- Archivos ----------

/// Los archivos de una ruta cuyo último tramo lleva `*` (`webui.db*`, `*.dll`); sin `*`, ella misma si existe.
fn coinciden(ruta: &Path) -> Vec<PathBuf> {
    let nombre = ruta.file_name().unwrap_or_default().to_string_lossy().to_lowercase();
    let Some((antes, despues)) = nombre.split_once('*') else { return if ruta.exists() { vec![ruta.into()] } else { vec![] } };
    std::fs::read_dir(ruta.parent().unwrap_or(ruta))
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| {
            let n = e.file_name().to_string_lossy().to_lowercase();
            e.path().is_file() && n.len() >= antes.len() + despues.len() && n.starts_with(antes) && n.ends_with(despues)
        })
        .map(|e| e.path())
        .collect()
}

/// Copia un archivo o una carpeta entera dentro de `destino`. Los junctions no se siguen: se crea otro igual.
fn copiar_en(origen: &Path, destino: &Path) -> Result<()> {
    let a = destino.join(origen.file_name().context("ruta sin nombre")?);
    if origen.is_dir() {
        std::fs::create_dir_all(&a)?;
        for e in std::fs::read_dir(origen)? {
            let e = e?;
            if let Ok(d) = junction::get_target(e.path()) {
                junction::create(d, a.join(e.file_name()))?;
                continue;
            }
            if e.file_type()?.is_symlink() {
                continue;
            }
            copiar_en(&e.path(), &a)?;
        }
    } else {
        std::fs::create_dir_all(destino)?;
        std::fs::copy(origen, &a).with_context(|| format!("no se pudo copiar {}", origen.display()))?;
    }
    Ok(())
}

/// Quita una carpeta con sus archivos de solo lectura (los de `.git` lo son).
fn quitar(dir: &Path) -> Result<()> {
    if !dir.exists() {
        return Ok(());
    }
    klab_core::disco::recorrer(dir, &mut |f, _| {
        if klab_core::atributos::atributos(f).is_some_and(|a| a & klab_core::atributos::SOLO_LECTURA != 0) {
            let _ = klab_core::atributos::poner_atributos(f, 0);
        }
    });
    std::fs::remove_dir_all(dir).with_context(|| format!("no se pudo quitar {}", dir.display()))
}

/// Cambia una carpeta por otra ya preparada: si algo falla, la de antes vuelve a su sitio.
fn cambiar_carpeta(dir: &Path, nueva: &Path) -> Result<()> {
    let fuera = dir.with_file_name(format!("{}.klab-antes", dir.file_name().unwrap_or_default().to_string_lossy()));
    quitar(&fuera)?;
    std::fs::rename(dir, &fuera).with_context(|| format!("{} está en uso", dir.display()))?;
    let res = copiar_en(nueva, dir.parent().unwrap_or(dir));
    if res.is_err() {
        let _ = quitar(dir);
        std::fs::rename(&fuera, dir)?;
        return res;
    }
    quitar(&fuera)
}

/// Cierra un programa y espera a que no quede nada suyo en marcha.
pub fn cerrar_y_esperar(app: &AppHandle, st: &App, p: &Programa) -> Result<()> {
    crate::reposo::se_va_a_reabrir(st, &p.id);
    crate::ordenes::ejecutar(app, "accion", &json!({ "id": p.id, "que": "cerrar" })).map_err(anyhow::Error::msg)?;
    let fin = Instant::now() + Duration::from_secs(60);
    while st.estado_de(p).encendido {
        ensure!(Instant::now() < fin, "{} no se ha cerrado en un minuto: no se ha cambiado nada", p.nombre);
        std::thread::sleep(Duration::from_millis(500));
    }
    Ok(())
}

// ---------- Un trabajo ----------

struct Faena<'a> {
    app: &'a AppHandle,
    st: &'a App,
    p: &'a Programa,
    log: std::fs::File,
    ruta_log: PathBuf,
}

impl Faena<'_> {
    fn raiz(&self) -> &Raiz {
        &self.st.raiz
    }

    fn datos(&self) -> &Path {
        self.st.datos.dir()
    }

    fn decir(&mut self, t: &str) {
        let _ = writeln!(self.log, "{t}");
    }

    fn paso(&mut self, t: &str) -> Result<()> {
        self.comprobar_parada()?;
        self.decir(&format!("\n\u{1b}[1;36m── {t}\u{1b}[0m"));
        self.st.trabajos.paso(&self.p.id, t)
    }

    fn comprobar_parada(&self) -> Result<()> {
        self.st.trabajos.seguir(&self.p.id)
    }

    /// Ejecuta algo con la salida en el registro y espera a que acabe. Devuelve si ha ido bien.
    fn correr(&mut self, c: &mut Command) -> Result<bool> {
        c.stdin(Stdio::null()).stdout(self.log.try_clone()?).stderr(self.log.try_clone()?).env("PYTHONUNBUFFERED", "1").env("PYTHONUTF8", "1").creation_flags(0x0800_0000);
        self.st.trabajos.correr(&self.p.id, c)
    }

    fn entornos(&self) -> Vec<Entorno> {
        dependencias::entornos(self.p, self.raiz())
    }

    fn cerrar(&mut self) -> Result<()> {
        self.paso("Cerrando el programa")?;
        cerrar_y_esperar(self.app, self.st, self.p)
    }

    // ----- Programa -----

    fn guardar_copia(&mut self, version: &str) -> Result<()> {
        let acc = self.p.actualizar.as_ref().context("no tiene actualizador")?.clone();
        self.paso("Guardando una copia de la versión de ahora")?;
        let dir = dir_copia(self.datos(), &self.p.id);
        let tmp = dir.with_extension("tmp");
        quitar(&tmp)?;
        std::fs::create_dir_all(&tmp)?;
        let base = self.p.carpeta(self.raiz());
        for (i, x) in acc.copia.iter().enumerate() {
            for f in coinciden(&base.join(self.raiz().expandir(x))) {
                copiar_en(&f, &tmp.join("archivos").join(i.to_string()))?;
            }
        }
        let commit = match &self.p.version {
            Some(Version::Git { ruta }) => Some(git(&base.join(ruta), &["rev-parse", "HEAD"])?),
            _ => None,
        };
        let c = Copia { version: version.into(), cuando: ahora(), commit, archivos: acc.copia.clone(), paquetes: self.entornos().into_iter().map(|e| (e.ruta.clone(), versiones(&e))).collect() };
        std::fs::write(tmp.join("copia.json"), serde_json::to_vec_pretty(&c)?)?;
        quitar(&dir)?;
        std::fs::rename(&tmp, &dir)?;
        self.decir(&format!("Copia guardada en {}", dir.display()));
        Ok(())
    }

    fn version(&self) -> String {
        self.st.detalles.version(self.p, self.raiz(), true).map(|v| format!("{}{}", v.version, if v.detalle.contains(" · ") { format!(" ({})", v.detalle) } else { String::new() })).unwrap_or_default()
    }

    fn programa(&mut self) -> Result<String> {
        let acc = self.p.actualizar.clone().context("no tiene actualizador")?;
        let antes = self.version();
        self.guardar_copia(&antes)?;
        self.paso("Actualizando con su actualizador")?;
        let base = self.p.carpeta(self.raiz());
        let (ejecutar, args) = match &acc.consola {
            Some(o) => (&o.ejecutar, &o.argumentos),
            None => (&acc.lanzador, &acc.argumentos),
        };
        let guion = base.join(ejecutar);
        ensure!(guion.extension().is_some_and(|e| e.eq_ignore_ascii_case("ps1")) && guion.is_file(), "no existe el actualizador {}", guion.display());
        let comillas = |s: &str| format!("'{}'", s.replace('\'', "''"));
        // Los parámetros (`-NoPause`) van tal cual: entre comillas PowerShell los tomaría por texto.
        let args: Vec<String> = args.iter().map(|a| if a.starts_with('-') { a.clone() } else { comillas(a) }).collect();
        let orden = format!("[Console]::OutputEncoding = [Text.UTF8Encoding]::new($false); & {} {}; exit $LASTEXITCODE", comillas(&guion.to_string_lossy()), args.join(" "));
        let desde = self.log.metadata()?.len() as usize;
        let bien = self.correr(Command::new("powershell.exe").args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-Command", &orden]).current_dir(&base))?;
        // Algunos actualizadores acaban bien aunque fallen: lo dicen en una línea «ERROR: ...».
        let dicho = std::fs::read(&self.ruta_log).unwrap_or_default();
        let dicho = String::from_utf8_lossy(dicho.get(desde..).unwrap_or_default()).into_owned();
        if let Some(e) = dicho.lines().map(str::trim).find(|l| l.starts_with("ERROR:")) {
            bail!("{}", e.trim_start_matches("ERROR:").trim());
        }
        ensure!(bien, "su actualizador ha fallado: mira su registro");
        self.paso("Comprobando")?;
        let despues = self.version();
        ensure!(!despues.is_empty() || self.p.version.is_none(), "ha acabado, pero ahora no se sabe su versión: mira su registro");
        let nuevos: Vec<String> = self.entornos().into_iter().flat_map(|e| e.avisos).collect();
        for a in &nuevos {
            self.decir(&format!("Aviso: {a}"));
        }
        let cola = if nuevos.is_empty() { String::new() } else { format!(". Hay {} avisos en sus dependencias", nuevos.len()) };
        Ok(if antes == despues { format!("Ya estaba al día ({despues}){cola}") } else { format!("{antes} → {despues}{cola}") })
    }

    fn volver(&mut self) -> Result<String> {
        let c = copia_de(self.datos(), &self.p.id).context("no hay ninguna copia")?;
        let dir = dir_copia(self.datos(), &self.p.id);
        let base = self.p.carpeta(self.raiz());
        if let (Some(sha), Some(Version::Git { ruta })) = (&c.commit, &self.p.version) {
            self.paso("Volviendo al código de antes")?;
            // --keep respeta los parches locales, y se niega (sin tocar nada) si chocan.
            let d = base.join(ruta);
            ensure!(self.correr(Command::new("git").args(["reset", "--keep", sha]).current_dir(&d))?, "git no ha podido volver: hay cambios locales que chocan");
        }
        for (i, x) in c.archivos.iter().enumerate() {
            let guardado = dir.join("archivos").join(i.to_string());
            if !guardado.is_dir() {
                continue;
            }
            self.paso(&format!("Recuperando {x}"))?;
            let ruta = base.join(self.raiz().expandir(x));
            let padre = ruta.parent().context("ruta sin carpeta")?;
            let de_ahora = coinciden(&ruta);
            if !ruta.starts_with(&base) {
                // Datos del usuario: lo de ahora se aparta antes.
                let aparte = self.datos().join("copias").join(&self.p.id).join("_antes-de-volver").join(crate::detalle::fecha());
                for f in &de_ahora {
                    copiar_en(f, &aparte)?;
                }
                self.decir(&format!("Lo que había ahora queda en {}", aparte.display()));
            }
            if ruta.is_dir() {
                cambiar_carpeta(&ruta, &guardado.join(ruta.file_name().unwrap_or_default()))?;
                continue;
            }
            for f in de_ahora {
                std::fs::remove_file(&f).with_context(|| format!("{} está en uso", f.display()))?;
            }
            for f in std::fs::read_dir(&guardado)? {
                copiar_en(&f?.path(), padre)?;
            }
        }
        if c.archivos.iter().any(|a| a == "uv.lock") {
            // Su uv.lock dice todas las versiones, también las que no están en PyPI.
            self.paso("Recuperando los paquetes")?;
            ensure!(self.correr(Command::new("uv").args(["sync", "--frozen", "--color", "never"]).current_dir(&base))?, "no se han podido recuperar los paquetes: mira su registro");
        } else {
            for (entorno, antes) in &c.paquetes {
                self.volver_paquetes(entorno, antes)?;
            }
        }
        self.paso("Comprobando")?;
        quitar(&dir)?;
        Ok(format!("De vuelta en {}", self.version()))
    }

    // ----- Paquetes -----

    fn carpeta_entorno(&self, entorno: &str) -> Result<PathBuf> {
        let base = self.p.carpeta(self.raiz());
        dependencias::carpetas(self.p, self.raiz()).into_iter().find(|d| d.strip_prefix(&base).unwrap_or(d).display().to_string() == entorno).with_context(|| format!("no existe el entorno {entorno}"))
    }

    /// `uv pip install`, sin dejar que cambien los paquetes fijados (torch y los que van a juego).
    fn instalar(&mut self, dir: &Path, que: &[String]) -> Result<bool> {
        let hay = self.entornos().into_iter().find(|e| self.p.carpeta(self.raiz()).join(&e.ruta) == *dir).map(|e| versiones(&e)).unwrap_or_default();
        let fijos: String = self.p.fijados.iter().filter_map(|n| Some(format!("{n}=={}\n", hay.get(n)?))).collect();
        let f = std::env::temp_dir().join(format!("klab-fijos-{}.txt", self.p.id));
        std::fs::write(&f, fijos)?;
        let r = self.correr(Command::new("uv").args(["pip", "install", "--color", "never", "--python"]).arg(dir).arg("--constraints").arg(&f).args(que));
        let _ = std::fs::remove_file(f);
        r
    }

    fn volver_paquetes(&mut self, entorno: &str, antes: &BTreeMap<String, String>) -> Result<()> {
        let dir = self.carpeta_entorno(entorno)?;
        let base = self.p.carpeta(self.raiz());
        let hay = self.entornos().into_iter().find(|e| base.join(&e.ruta) == dir).map(|e| versiones(&e)).unwrap_or_default();
        let cambiados: Vec<String> = antes.iter().filter(|(n, v)| hay.get(*n) != Some(v)).map(|(n, v)| format!("{n}=={v}")).collect();
        if cambiados.is_empty() {
            return Ok(());
        }
        self.paso(&format!("Recuperando {} paquetes de {entorno}", cambiados.len()))?;
        let mut c = Command::new("uv");
        c.args(["pip", "install", "--color", "never", "--no-deps", "--python"]).arg(&dir);
        // Las versiones con CUDA (`2.13.0+cu130`) no están en PyPI, sino en el índice de PyTorch.
        if let Some(cu) = cambiados.iter().filter_map(|x| x.split_once("+cu")).map(|(_, n)| n.chars().take_while(char::is_ascii_digit).collect::<String>()).next() {
            c.args(["--extra-index-url", &format!("https://download.pytorch.org/whl/cu{cu}"), "--index-strategy", "unsafe-best-match"]);
        }
        ensure!(self.correr(c.args(&cambiados))?, "no se han podido recuperar todos los paquetes: mira su registro");
        Ok(())
    }

    fn paquetes(&mut self, entorno: &str, nombres: &[String]) -> Result<String> {
        ensure!(self.p.paquetes_sueltos, "las versiones las elige {}: se actualizan con él", self.p.nombre);
        let vistos = self.st.novedades.de(self.datos(), &self.p.id).map(|d| d.paquetes).unwrap_or_default();
        let mut que = Vec::new();
        for n in nombres {
            let x = vistos.iter().find(|x| x.entorno == entorno && x.nombre == *n).with_context(|| format!("no hay ninguna versión nueva de {n}"))?;
            ensure!(x.retenido.is_empty(), "{n} está retenido: {}", x.retenido.join("; "));
            que.push(format!("{}=={}", x.nombre, x.ultima));
        }
        ensure!(!que.is_empty(), "no hay nada que actualizar");
        let dir = self.carpeta_entorno(entorno)?;
        let foto = |s: &Self| s.entornos().into_iter().find(|e| e.ruta == entorno).unwrap_or_default();
        let antes = foto(self);
        self.paso(&format!("Actualizando {}", que.join(", ")))?;
        let res = self.instalar(&dir, &que);
        let despues = foto(self);
        let choques: Vec<String> = despues.avisos.iter().filter(|a| !antes.avisos.contains(a)).cloned().collect();
        if matches!(res, Ok(true)) && choques.is_empty() {
            return Ok(if que.len() == 1 { format!("{} actualizado", que[0].replace("==", " ")) } else { format!("{} paquetes actualizados", que.len()) });
        }
        for a in &choques {
            self.decir(&format!("No encaja: {a}"));
        }
        // Aunque se haya parado a mitad, el entorno vuelve a como estaba.
        self.st.trabajos.parar.lock().unwrap().retain(|x| *x != self.p.id);
        self.volver_paquetes(entorno, &versiones(&antes))?;
        res?;
        bail!("{}; se ha dejado todo como estaba", choques.first().map_or("no se han podido instalar".to_string(), |c| format!("no encaja con lo demás ({c})")))
    }

    // ----- Nodos -----

    fn nodos(&mut self, nombres: &[String]) -> Result<String> {
        let vistos = self.st.novedades.de(self.datos(), &self.p.id).map(|d| d.nodos).unwrap_or_default();
        let carpetas = novedades::carpetas_nodos(self.p, self.raiz());
        let (mut bien, mut mal) = (Vec::new(), Vec::new());
        for n in nombres {
            let ultima = vistos.iter().find(|x| x.nombre == *n && x.hay).map(|x| x.ultima.clone()).with_context(|| format!("{n} no tiene ninguna versión nueva"))?;
            let dir = carpetas.iter().find(|c| c.file_name().is_some_and(|x| x.to_string_lossy() == *n)).with_context(|| format!("no existe el nodo {n}"))?.clone();
            match self.nodo(n, &dir, &ultima) {
                Ok(()) => bien.push(n.clone()),
                Err(e) => {
                    self.comprobar_parada()?;
                    self.decir(&format!("\u{1b}[31mERROR en {n}: {e:#}\u{1b}[0m"));
                    mal.push(format!("{n}: {e:#}"));
                }
            }
        }
        ensure!(mal.is_empty(), "{}{}", mal.join("; "), if bien.is_empty() { String::new() } else { format!(". Actualizados: {}", bien.join(", ")) });
        Ok(if bien.len() == 1 { format!("{} actualizado", bien[0]) } else { format!("{} nodos actualizados", bien.len()) })
    }

    fn nodo(&mut self, nombre: &str, dir: &Path, ultima: &str) -> Result<()> {
        self.paso(&format!("{nombre}: {ultima}"))?;
        // La copia, fuera de custom_nodes: ComfyUI cargaría los dos.
        let copia = dir_nodo(self.datos(), &self.p.id, nombre);
        let tmp = copia.with_file_name(format!("{nombre}.tmp"));
        quitar(&tmp)?;
        copiar_en(dir, &tmp)?;
        quitar(&copia)?;
        std::fs::rename(&tmp, &copia)?;
        let guardado = copia.join(nombre);
        let res = (|| -> Result<()> {
            match novedades::nodo(dir).context("no se sabe cómo se instaló")? {
                Nodo::Git => {
                    ensure!(self.correr(Command::new("git").args(["pull", "--ff-only", "--autostash"]).current_dir(dir))?, "git no ha podido actualizarlo");
                    // Con `--autostash`, git acaba bien aunque los cambios locales choquen, y deja los archivos rotos.
                    ensure!(git(dir, &["ls-files", "--unmerged"])?.is_empty(), "tiene cambios tuyos que chocan con la versión nueva");
                }
                Nodo::Registro { id, .. } => self.nodo_del_registro(&id, dir, ultima)?,
            }
            let lee = |d: &Path| std::fs::read(d.join("requirements.txt")).ok();
            let req = dir.join("requirements.txt");
            if req.is_file() && lee(dir) != lee(&guardado) {
                let env = dependencias::carpetas(self.p, self.raiz()).into_iter().next().context("no hay entorno de Python")?;
                self.decir("Pide otros paquetes:");
                ensure!(self.instalar(&env, &["-r".into(), req.display().to_string()])?, "no se han podido instalar sus paquetes");
            }
            Ok(())
        })();
        if res.is_err() {
            self.decir("Se deja el nodo como estaba.");
            cambiar_carpeta(dir, &guardado)?;
        }
        res
    }

    /// Como lo hace el gestor de ComfyUI: se baja el zip, se quitan los archivos de la versión anterior que ya no están
    /// (los de `.tracking`) y lo que haya añadido el usuario se queda.
    fn nodo_del_registro(&mut self, id: &str, dir: &Path, version: &str) -> Result<()> {
        let v = novedades::json_de(&format!("{}/{id}/install?version={version}", novedades::REGISTRO))?;
        let url = v["downloadUrl"].as_str().filter(|u| u.starts_with("https://")).context("el registro no da la descarga")?;
        let tmp = std::env::temp_dir().join(format!("klab-nodo-{id}"));
        quitar(&tmp)?;
        let x = tmp.join("x");
        std::fs::create_dir_all(&x)?;
        self.decir(&format!("Descargando {url}"));
        let mut r = novedades::agente(900).get(url).call()?;
        ensure!(r.status().is_success(), "la descarga ha respondido {}", r.status());
        let zip = tmp.join("node.zip");
        let n = std::io::copy(&mut r.body_mut().as_reader(), &mut std::fs::File::create(&zip)?)?;
        self.decir(&format!("{:.1} MB", n as f64 / 1048576.0));
        let tar = PathBuf::from(std::env::var("SystemRoot").unwrap_or_else(|_| "C:\\Windows".into())).join("System32").join("tar.exe");
        ensure!(self.correr(Command::new(tar).arg("-xf").arg(&zip).arg("-C").arg(&x))?, "el zip no se puede abrir");
        let mut nuevos = Vec::new();
        klab_core::disco::recorrer(&x, &mut |f, _| nuevos.push(f.strip_prefix(&x).unwrap_or(f).to_string_lossy().replace('\\', "/")));
        ensure!(nuevos.iter().any(|f| f == "pyproject.toml"), "el zip no parece un nodo");
        let seguimiento = dir.join(".tracking");
        for viejo in std::fs::read_to_string(&seguimiento)?.lines().map(str::trim).filter(|l| !l.is_empty() && !nuevos.iter().any(|n| n == l)) {
            let f = dir.join(viejo);
            // La lista la escribió otro programa: solo se quita lo que esté dentro del nodo.
            if !viejo.contains("..") && f.starts_with(dir) && f.is_file() {
                std::fs::remove_file(f)?;
            }
        }
        for f in &nuevos {
            let d = dir.join(f);
            std::fs::create_dir_all(d.parent().unwrap_or(dir))?;
            std::fs::copy(x.join(f), &d).with_context(|| format!("no se pudo escribir {}", d.display()))?;
        }
        std::fs::write(&seguimiento, nuevos.join("\n"))?;
        quitar(&tmp)
    }

    fn volver_nodo(&mut self, nombre: &str) -> Result<String> {
        let copia = dir_nodo(self.datos(), &self.p.id, nombre);
        ensure!(nodos_con_copia(self.datos(), &self.p.id).iter().any(|n| n == nombre), "no hay copia de ese nodo");
        let dir = novedades::carpetas_nodos(self.p, self.raiz()).into_iter().find(|c| c.file_name().is_some_and(|x| x.to_string_lossy() == nombre)).context("no existe ese nodo")?;
        self.paso(&format!("Volviendo a la versión anterior de {nombre}"))?;
        cambiar_carpeta(&dir, &copia.join(nombre))?;
        quitar(&copia)?;
        Ok(format!("{nombre}, como estaba antes de actualizarlo"))
    }
}

fn versiones(e: &Entorno) -> BTreeMap<String, String> {
    e.paquetes.iter().map(|p| (p.nombre.clone(), p.version.clone())).collect()
}

fn git(dir: &Path, args: &[&str]) -> Result<String> {
    let (bien, s) = version::salida(Path::new("git"), args, dir)?;
    ensure!(bien, "git: {}", s.lines().next().unwrap_or("falló"));
    Ok(s)
}

// ---------- La cola ----------

/// Lo que se queda a la vista «actualizado».
const A_LA_VISTA_S: f64 = 600.0;

fn caducado(t: &Trabajo, ahora: f64) -> bool {
    t.bien && t.fin.is_some_and(|f| ahora - f > A_LA_VISTA_S)
}

impl Trabajos {
    /// El que está en marcha o el último que acabó. Los que acabaron bien se olvidan solos en un rato; los que
    /// fallaron se quedan hasta que se quiten.
    pub fn de(&self, id: &str) -> Option<Trabajo> {
        self.mapa.lock().unwrap().get(id).filter(|t| !caducado(t, ahora())).cloned()
    }

    /// Todos, con su id.
    pub fn todos(&self) -> Vec<(String, Trabajo)> {
        self.mapa.lock().unwrap().iter().map(|(k, t)| (k.clone(), t.clone())).collect()
    }

    /// Apunta uno que empieza, si no hay ya otro de lo mismo.
    pub fn nuevo(&self, id: &str, que: &str) -> Result<()> {
        let mut m = self.mapa.lock().unwrap();
        ensure!(m.get(id).is_none_or(|t| t.fin.is_some()), "ya se está actualizando");
        m.insert(id.into(), Trabajo { que: que.into(), paso: "Esperando su turno".into(), progreso: None, inicio: ahora(), fin: None, bien: false, mensaje: String::new() });
        self.parar.lock().unwrap().retain(|x| x != id);
        Ok(())
    }

    pub fn en_marcha(&self, id: &str) -> bool {
        self.mapa.lock().unwrap().get(id).is_some_and(|t| t.fin.is_none())
    }

    /// Van de uno en uno: mientras no se suelte, los demás esperan.
    pub fn turno(&self) -> std::sync::MutexGuard<'_, ()> {
        self.turno.lock().unwrap()
    }

    /// Falla si se ha pedido pararlo.
    pub fn seguir(&self, id: &str) -> Result<()> {
        ensure!(!self.parar.lock().unwrap().iter().any(|x| x == id), "la has parado");
        Ok(())
    }

    /// Por dónde va.
    pub fn paso(&self, id: &str, t: &str) -> Result<()> {
        self.bajando(id, t, None)
    }

    /// Por dónde va y cuánto lleva bajado.
    pub fn bajando(&self, id: &str, t: &str, progreso: Option<Progreso>) -> Result<()> {
        self.seguir(id)?;
        if let Some(x) = self.mapa.lock().unwrap().get_mut(id) {
            (x.paso, x.progreso) = (t.into(), progreso);
        }
        Ok(())
    }

    /// Ejecuta algo, que se puede parar, y espera a que acabe. Devuelve si ha ido bien.
    pub fn correr(&self, id: &str, c: &mut Command) -> Result<bool> {
        self.seguir(id)?;
        let mut h = c.spawn().with_context(|| format!("no se pudo ejecutar {}", c.get_program().to_string_lossy()))?;
        *self.proceso.lock().unwrap() = Some((id.into(), h.id()));
        let s = h.wait();
        *self.proceso.lock().unwrap() = None;
        self.seguir(id)?;
        Ok(s?.success())
    }

    pub fn acabar(&self, id: &str, res: Result<String>) {
        if let Some(t) = self.mapa.lock().unwrap().get_mut(id) {
            t.fin = Some(ahora());
            t.bien = res.is_ok();
            t.mensaje = res.unwrap_or_else(|e| format!("{e:#}"));
        }
    }

    /// Olvida el resultado de uno que ya acabó.
    pub fn visto(&self, id: &str) {
        self.mapa.lock().unwrap().retain(|k, t| k != id || t.fin.is_none());
    }

    pub fn parar(&self, id: &str) -> Result<()> {
        ensure!(self.mapa.lock().unwrap().get(id).is_some_and(|t| t.fin.is_none()), "no se está actualizando");
        self.parar.lock().unwrap().push(id.into());
        let pid = self.proceso.lock().unwrap().as_ref().filter(|(x, _)| x == id).map(|(_, p)| *p);
        pid.map_or(Ok(()), |p| acciones::terminar(&[p]))
    }
}

/// Empieza en segundo plano. Si el programa está en marcha y hay que cerrarlo, solo con `cerrar`.
pub fn empezar(app: &AppHandle, p: Programa, pedido: Pedido, cerrar: bool) -> Result<()> {
    let st = app.state::<App>();
    let que = match &pedido {
        Pedido::Programa => {
            ensure!(p.actualizar.is_some(), "{} no tiene actualizador", p.nombre);
            format!("Actualizar {}", p.nombre)
        }
        Pedido::Nodos { nombres } if nombres.len() == 1 => format!("Actualizar {}", nombres[0]),
        Pedido::Nodos { nombres } => format!("Actualizar {} nodos", nombres.len()),
        Pedido::Paquetes { nombres, .. } if nombres.len() == 1 => format!("Actualizar {}", nombres[0]),
        Pedido::Paquetes { nombres, .. } => format!("Actualizar {} paquetes", nombres.len()),
        Pedido::Volver => format!("Volver a la versión anterior de {}", p.nombre),
        Pedido::VolverNodo { nombre } => format!("Volver a la versión anterior de {nombre}"),
    };
    let en_marcha = st.estado_de(&p).encendido;
    let hay_que_cerrar = en_marcha && !(matches!(pedido, Pedido::Programa) && p.actualizar.as_ref().is_some_and(|a| a.en_marcha));
    ensure!(!hay_que_cerrar || cerrar, "{} está en marcha: hay que cerrarlo antes", p.nombre);
    ensure!(!hay_que_cerrar || p.cerrar.is_some() || !p.arrancar.is_empty(), "{} está en marcha y K-Lab no puede cerrarlo: ciérralo tú antes", p.nombre);
    st.trabajos.nuevo(&p.id, &que)?;
    let app = app.clone();
    std::thread::spawn(move || {
        let st = app.state::<App>();
        let _turno = st.trabajos.turno();
        let res = (|| -> Result<String> {
            let ruta_log = registro(st.datos.dir(), &p.id);
            std::fs::create_dir_all(ruta_log.parent().unwrap_or(Path::new(".")))?;
            let _ = std::fs::remove_file(&ruta_log);
            let log = std::fs::OpenOptions::new().create(true).append(true).open(&ruta_log)?;
            let mut f = Faena { app: &app, st: &st, p: &p, log, ruta_log };
            f.decir(&format!("{que} · {}", crate::detalle::fecha()));
            if hay_que_cerrar {
                f.cerrar()?;
            }
            let mut res = match &pedido {
                Pedido::Programa => f.programa(),
                Pedido::Nodos { nombres } => f.nodos(nombres),
                Pedido::Paquetes { entorno, nombres } => f.paquetes(entorno, nombres),
                Pedido::Volver => f.volver(),
                Pedido::VolverNodo { nombre } => f.volver_nodo(nombre),
            };
            // Aunque haya fallado: si estaba en marcha, se deja en marcha.
            if hay_que_cerrar && !st.estado_de(&p).encendido {
                f.decir("\nVolviendo a arrancar el programa");
                crate::reposo::reabierto(&app, &p);
                if let Err(e) = crate::ordenes::ejecutar(&app, "accion", &json!({ "id": p.id, "que": "arrancar" })) {
                    res = res.and_then(|m| Err(anyhow::anyhow!("{m}, pero no se ha podido volver a arrancar: {e}")));
                }
            }
            match &res {
                Ok(m) => f.decir(&format!("\n\u{1b}[1;32m{m}\u{1b}[0m")),
                Err(e) => f.decir(&format!("\n\u{1b}[1;31mERROR: {e:#}\u{1b}[0m")),
            }
            res
        })();
        st.detalles.olvidar();
        // Solo lo que ha podido cambiar: GitHub deja hacer pocas consultas por hora.
        st.novedades.mirar(&app, &p, match &pedido {
            Pedido::Programa | Pedido::Volver => Que::Programa,
            Pedido::Paquetes { .. } => Que::Paquetes,
            Pedido::Nodos { nombres } => Que::Nodos(nombres.clone()),
            Pedido::VolverNodo { nombre } => Que::Nodos(vec![nombre.clone()]),
        });
        st.trabajos.acabar(&p.id, res);
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn copia_coincidencias_y_cambia_carpetas() {
        let t = tempfile::tempdir().unwrap();
        let d = t.path().join("p");
        std::fs::create_dir_all(d.join("sub")).unwrap();
        for f in ["web.db", "web.db-wal", "otro.db", "sub\\x"] {
            std::fs::write(d.join(f), f).unwrap();
        }
        let mut v: Vec<_> = coinciden(&d.join("web.db*")).iter().map(|p| p.file_name().unwrap().to_string_lossy().into_owned()).collect();
        v.sort();
        assert_eq!(v, ["web.db", "web.db-wal"]);
        assert_eq!(coinciden(&d.join("nada")).len(), 0);
        junction::create(d.join("sub"), d.join("actual")).unwrap();
        // Se guarda, se cambia y se recupera, también con archivos de solo lectura (los de .git).
        let copia = t.path().join("copia");
        copiar_en(&d, &copia).unwrap();
        std::fs::write(d.join("nuevo"), "n").unwrap();
        klab_core::atributos::poner_atributos(&d.join("nuevo"), klab_core::atributos::SOLO_LECTURA).unwrap();
        cambiar_carpeta(&d, &copia.join("p")).unwrap();
        assert!(!d.join("nuevo").exists());
        assert_eq!(std::fs::read_to_string(d.join("sub").join("x")).unwrap(), "sub\\x");
        assert_eq!(junction::get_target(d.join("actual")).unwrap(), d.join("sub"));
        assert!(!t.path().join("p.klab-antes").exists());
    }

    #[test]
    fn lo_que_acaba_bien_se_olvida() {
        let t = |bien, fin| Trabajo { que: String::new(), paso: String::new(), progreso: None, inicio: 0.0, fin, bien, mensaje: String::new() };
        assert!(!caducado(&t(true, None), 9999.0));
        assert!(!caducado(&t(true, Some(9000.0)), 9500.0));
        assert!(caducado(&t(true, Some(9000.0)), 9999.0));
        assert!(!caducado(&t(false, Some(9000.0)), 99999.0));
    }

    #[test]
    fn entiende_lo_que_se_pide() {
        let p: Pedido = serde_json::from_value(json!({ "que": "paquetes", "id": "x", "entorno": "e", "nombres": ["a"] })).unwrap();
        assert!(matches!(p, Pedido::Paquetes { .. }));
        assert!(matches!(serde_json::from_value(json!({ "que": "volver_nodo", "nombre": "n" })).unwrap(), Pedido::VolverNodo { .. }));
        assert!(serde_json::from_value::<Pedido>(json!({ "que": "borrar" })).is_err());
    }
}
