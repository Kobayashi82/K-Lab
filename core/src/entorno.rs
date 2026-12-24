//! Lo que pide `entorno.json`: junctions, variables de usuario, archivos y ajustes de otros programas. K-Lab lo revisa al
//! arrancar y rehace lo que falte, para que una instalación de cero o algo borrado sin querer se arregle solo.
//!
//! Nunca borra una carpeta de verdad: un junction solo se crea donde no hay nada, o se cambia si ya era un junction.
//! Quitar una entrada de la lista deja de vigilarla, pero no borra nada del disco ni del registro.
//!
//! Se puede editar desde la interfaz (`guardar`): cada entrada se comprueba antes de escribir el archivo.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail, ensure};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::rutas::{Raiz, misma_ruta};

#[derive(Debug, Deserialize)]
pub struct Entorno {
    #[serde(default)]
    pub junctions: Vec<Junction>,
    #[serde(default)]
    pub variables_usuario: Vec<Variable>,
    #[serde(default)]
    pub ajustes_json: Vec<Ajuste>,
    #[serde(default)]
    pub cortafuegos: Vec<Regla>,
    #[serde(default)]
    pub carpetas: Vec<CarpetaConIcono>,
    #[serde(default)]
    pub archivos: Vec<Archivo>,
}

/// Un archivo del repo que tiene que estar igual dentro de un programa (el `user.css` de ComfyUI).
#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Archivo {
    pub ruta: String,
    /// El del repo, relativo a él (`recursos\comfyui\user.css`).
    pub origen: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub motivo: String,
}

/// Una carpeta de `E:\K-Lab` con su icono en el Explorador: K-Lab la crea si falta, copia el icono dentro
/// (`klab-<huella>.ico`, oculto) y escribe su `desktop.ini`.
#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CarpetaConIcono {
    pub ruta: String,
    /// Un `.ico` del repo, relativo a él (`recursos\carpetas\audio.ico`).
    pub icono: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub motivo: String,
}

fn es_falso(b: &bool) -> bool {
    !*b
}

/// Una regla de entrada del cortafuegos de Windows para un puerto TCP.
#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Regla {
    pub nombre: String,
    pub puerto: u16,
    /// `any`, `private`, `public`, `domain` o varios separados por comas.
    pub perfil: String,
    /// Desde dónde se puede entrar, como lo entiende netsh (`localsubnet,10.0.0.0/24`). Sin él, desde cualquier sitio.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub remoto: Option<String>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub motivo: String,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Junction {
    pub ruta: String,
    /// Con `solo_comprobar`, `carpeta\*`: basta con que apunte a algo dentro de `carpeta`.
    pub destino: String,
    #[serde(default, skip_serializing_if = "es_falso")]
    pub solo_comprobar: bool,
    /// De compatibilidad durante el traslado: la ruta vieja de `ProjectAI` hacia la nueva. Se quita cuando ya nadie
    /// la usa.
    #[serde(default, skip_serializing_if = "es_falso")]
    pub temporal: bool,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub motivo: String,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Variable {
    pub nombre: String,
    /// `null`: la variable no debe existir.
    pub valor: Option<String>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub motivo: String,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Ajuste {
    pub archivo: String,
    pub clave: String,
    pub valor: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub motivo: String,
}

/// Las listas que se revisan y se pueden editar: clave en `entorno.json` y título.
pub const SECCIONES: &[(&str, &str)] =
    &[("junctions", "Junctions"), ("variables_usuario", "Variables de usuario"), ("ajustes_json", "Ajustes de otros programas"), ("cortafuegos", "Cortafuegos"), ("archivos", "Archivos"), ("carpetas", "Iconos de carpetas")];

fn titulo(seccion: &str) -> &'static str {
    SECCIONES.iter().find(|(c, _)| *c == seccion).map_or("", |(_, t)| t)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum Resultado {
    /// Ya estaba bien.
    Bien,
    /// Faltaba o no cuadraba, y se ha rehecho.
    Arreglado,
    /// No cuadra y no se ha podido (o no se ha querido) arreglar.
    Mal,
    /// No se puede comprobar todavía (por ejemplo, el programa aún no ha creado su archivo de ajustes).
    Aviso,
}

#[derive(Debug, Clone, Serialize)]
pub struct Comprobacion {
    /// La lista de `entorno.json` (`junctions`...) y la posición en ella: para editar la entrada.
    pub seccion: &'static str,
    pub indice: usize,
    pub grupo: &'static str,
    /// Un junction de compatibilidad durante el traslado.
    pub temporal: bool,
    pub que: String,
    pub resultado: Resultado,
    pub detalle: String,
    pub motivo: String,
}

fn archivo(r: &Raiz) -> PathBuf {
    r.repo.join("entorno.json")
}

pub fn leer(r: &Raiz) -> Result<Entorno> {
    serde_json::from_value(crudo(r)?).with_context(|| format!("{} no es válido", archivo(r).display()))
}

/// `entorno.json` tal cual, con `{raiz}` y las `%VARIABLES%` sin cambiar: lo que se edita.
pub fn crudo(r: &Raiz) -> Result<Value> {
    let ruta = archivo(r);
    let texto = std::fs::read_to_string(&ruta).with_context(|| format!("no se puede leer {}", ruta.display()))?;
    serde_json::from_str(texto.trim_start_matches('\u{feff}')).with_context(|| format!("{} no es JSON válido", ruta.display()))
}

/// Añade (`indice` vacío), cambia o quita (`entrada` vacía) una entrada de una lista, y escribe el archivo.
pub fn guardar(r: &Raiz, seccion: &str, indice: Option<usize>, entrada: Option<Value>) -> Result<()> {
    ensure!(SECCIONES.iter().any(|(c, _)| *c == seccion), "no hay ninguna lista «{seccion}»");
    let nueva = entrada.map(|e| validar(seccion, e)).transpose()?;
    let mut todo = crudo(r)?;
    let obj = todo.as_object_mut().context("entorno.json no es un objeto")?;
    let lista = obj.entry(seccion).or_insert_with(|| Value::Array(Vec::new())).as_array_mut().with_context(|| format!("«{seccion}» no es una lista"))?;
    match (indice, nueva) {
        (None, Some(e)) => lista.push(e),
        (Some(i), Some(e)) => *lista.get_mut(i).context("esa entrada ya no existe")? = e,
        (Some(i), None) => {
            ensure!(i < lista.len(), "esa entrada ya no existe");
            lista.remove(i);
        }
        (None, None) => bail!("falta la entrada"),
    }
    crate::guardado::escribir_bytes(&archivo(r), formato(&todo).as_bytes())
}

/// Comprueba una entrada y la deja limpia (sin campos vacíos ni desconocidos).
fn validar(seccion: &str, e: Value) -> Result<Value> {
    let vacio = |s: &str, que: &str| -> Result<()> {
        ensure!(!s.trim().is_empty(), "falta {que}");
        Ok(())
    };
    let v = match seccion {
        "junctions" => {
            let j: Junction = serde_json::from_value(e)?;
            vacio(&j.ruta, "la ruta")?;
            vacio(&j.destino, "el destino")?;
            ensure!(!j.solo_comprobar || j.destino.ends_with("\\*"), "con «solo comprobar», el destino acaba en \\* (la carpeta donde debe apuntar)");
            serde_json::to_value(j)?
        }
        "variables_usuario" => {
            let v: Variable = serde_json::from_value(e)?;
            vacio(&v.nombre, "el nombre")?;
            ensure!(!v.nombre.contains(['=', ' ', '%']), "el nombre de una variable no lleva espacios, «=» ni «%»");
            serde_json::to_value(v)?
        }
        "ajustes_json" => {
            let a: Ajuste = serde_json::from_value(e)?;
            vacio(&a.archivo, "el archivo")?;
            vacio(&a.clave, "la clave")?;
            serde_json::to_value(a)?
        }
        "cortafuegos" => {
            let c: Regla = serde_json::from_value(e)?;
            vacio(&c.nombre, "el nombre")?;
            ensure!(c.puerto > 0, "falta el puerto");
            ensure!(!c.nombre.contains(['"', '\'', '&', '|', '<', '>', '^', '%']), "el nombre no puede llevar comillas ni & | < > ^ %");
            ensure!(c.perfil.split(',').all(|p| ["any", "private", "public", "domain"].contains(&p.trim())), "perfil: any, private, public o domain (varios, con comas)");
            if let Some(x) = &c.remoto {
                ensure!(!x.is_empty() && x.chars().all(|ch| ch.is_ascii_alphanumeric() || ".,/:-".contains(ch)), "origen: direcciones, redes (10.0.0.0/24) o localsubnet, separadas por comas");
            }
            serde_json::to_value(c)?
        }
        "carpetas" => {
            let c: CarpetaConIcono = serde_json::from_value(e)?;
            vacio(&c.ruta, "la ruta")?;
            vacio(&c.icono, "el icono")?;
            ensure!(c.icono.to_lowercase().ends_with(".ico") && !c.icono.contains(':') && !c.icono.contains(".."), "el icono es un .ico del repo, relativo a él (recursos\\carpetas\\...)");
            serde_json::to_value(c)?
        }
        "archivos" => {
            let a: Archivo = serde_json::from_value(e)?;
            vacio(&a.ruta, "la ruta")?;
            vacio(&a.origen, "el archivo del repo")?;
            ensure!(!a.origen.contains(':') && !a.origen.contains("..") && !a.origen.starts_with(['\\', '/']), "el origen es un archivo del repo, relativo a él (recursos\\...)");
            serde_json::to_value(a)?
        }
        _ => bail!("no hay ninguna lista «{seccion}»"),
    };
    Ok(v)
}

/// `entorno.json` escrito para leerlo a mano: una clave por línea y una entrada de cada lista por línea.
fn formato(v: &Value) -> String {
    fn linea(v: &Value) -> String {
        match v {
            Value::Object(m) if !m.is_empty() => {
                format!("{{ {} }}", m.iter().map(|(k, x)| format!("{}: {}", Value::String(k.clone()), linea(x))).collect::<Vec<_>>().join(", "))
            }
            Value::Array(a) if !a.is_empty() => format!("[{}]", a.iter().map(linea).collect::<Vec<_>>().join(", ")),
            _ => v.to_string(),
        }
    }
    fn bloque(v: &Value, sangria: usize, out: &mut String) {
        let pad = " ".repeat(sangria + 2);
        match v {
            Value::Object(m) if !m.is_empty() => {
                out.push_str("{\n");
                for (i, (k, x)) in m.iter().enumerate() {
                    out.push_str(&format!("{pad}{}: ", Value::String(k.clone())));
                    bloque(x, sangria + 2, out);
                    out.push_str(if i + 1 < m.len() { ",\n" } else { "\n" });
                }
                out.push_str(&format!("{}}}", " ".repeat(sangria)));
            }
            Value::Array(a) if !a.is_empty() => {
                out.push_str("[\n");
                for (i, x) in a.iter().enumerate() {
                    out.push_str(&format!("{pad}{}{}", linea(x), if i + 1 < a.len() { ",\n" } else { "\n" }));
                }
                out.push_str(&format!("{}]", " ".repeat(sangria)));
            }
            _ => out.push_str(&linea(v)),
        }
    }
    let mut out = String::new();
    bloque(v, 0, &mut out);
    out.push('\n');
    out
}

/// Revisa todo; con `arreglar`, rehace lo que falte. Lo que pide ser administrador (el cortafuegos) solo se rehace con
/// `con_admin`, porque saca el aviso de Windows: al arrancar solo se comprueba.
pub fn revisar(r: &Raiz, arreglar: bool, con_admin: bool) -> Result<Vec<Comprobacion>> {
    let e = leer(r)?;
    let mut out = Vec::new();
    let mut poner = |seccion: &'static str, i: usize, temporal: bool, c: Comprobacion| out.push(Comprobacion { seccion, indice: i, grupo: titulo(seccion), temporal, ..c });
    for (i, j) in e.junctions.iter().enumerate() {
        poner("junctions", i, j.temporal, junction(r, j, arreglar));
    }
    let mut cambio_variables = false;
    for (i, v) in e.variables_usuario.iter().enumerate() {
        let c = variable(r, v, arreglar);
        cambio_variables |= c.resultado == Resultado::Arreglado;
        poner("variables_usuario", i, false, c);
    }
    if cambio_variables {
        avisar_cambio_de_variables();
    }
    for (i, a) in e.ajustes_json.iter().enumerate() {
        poner("ajustes_json", i, false, ajuste(r, a, arreglar));
    }
    for (i, c) in e.cortafuegos.iter().enumerate() {
        poner("cortafuegos", i, false, regla(c, arreglar && con_admin));
    }
    for (i, c) in e.carpetas.iter().enumerate() {
        poner("carpetas", i, false, carpeta(r, c, arreglar));
    }
    for (i, a) in e.archivos.iter().enumerate() {
        poner("archivos", i, false, copia(r, a, arreglar, con_admin));
    }
    Ok(out)
}

/// Una comprobación a medias: `revisar` le pone la lista, la posición y el grupo.
fn hecho(que: String, resultado: Resultado, detalle: String, motivo: &str) -> Comprobacion {
    Comprobacion { seccion: "", indice: 0, grupo: "", temporal: false, que, resultado, detalle, motivo: motivo.to_string() }
}

/// El destino de un junction (exista o no ese destino), o `None` si no hay nada o no es un junction.
/// (`junction::exists` dice que no cuando el destino ya no existe: no sirve para esto.)
fn destino_de(ruta: &Path) -> Option<PathBuf> {
    junction::get_target(ruta).ok()
}

/// Por carpetas enteras, no por letras: `Python310` no está dentro de `Python31`. Sin distinguir mayúsculas, como Windows.
fn dentro_de(ruta: &Path, base: &Path) -> bool {
    let bajo = |p: &Path| PathBuf::from(p.to_string_lossy().to_lowercase());
    bajo(ruta).starts_with(bajo(base))
}

fn junction(r: &Raiz, j: &Junction, arreglar: bool) -> Comprobacion {
    let ruta = r.ruta(&j.ruta);
    let quiero = r.ruta(&j.destino);
    let que = ruta.display().to_string();
    let actual = destino_de(&ruta);
    if j.solo_comprobar {
        let base = quiero.parent().unwrap_or(&quiero).to_path_buf();
        return match actual {
            Some(a) if dentro_de(&a, &base) => {
                if a.is_dir() { hecho(que, Resultado::Bien, format!("→ {}", a.display()), &j.motivo) } else { hecho(que, Resultado::Mal, format!("apunta a {}, que no existe", a.display()), &j.motivo) }
            }
            Some(a) => hecho(que, Resultado::Mal, format!("apunta a {}, fuera de {}", a.display(), base.display()), &j.motivo),
            None => hecho(que, Resultado::Mal, format!("debería ser un junction dentro de {} (lo crea el propio programa)", base.display()), &j.motivo),
        };
    }
    if actual.as_deref().is_some_and(|a| misma_ruta(a, &quiero)) {
        return hecho(que, Resultado::Bien, format!("→ {}", quiero.display()), &j.motivo);
    }
    if actual.is_none() && ruta.symlink_metadata().is_ok() {
        return hecho(que, Resultado::Mal, "existe y no es un junction: no se toca".into(), &j.motivo);
    }
    if !quiero.is_dir() {
        return hecho(que, Resultado::Mal, format!("el destino {} no existe", quiero.display()), &j.motivo);
    }
    let antes = actual.as_ref().map_or("no existe".to_string(), |a| format!("apuntaba a {}", a.display()));
    if !arreglar {
        return hecho(que, Resultado::Mal, format!("debería apuntar a {} ({antes})", quiero.display()), &j.motivo);
    }
    match crear_junction(&ruta, &quiero, actual.is_some()) {
        Ok(()) => hecho(que, Resultado::Arreglado, format!("→ {} ({antes})", quiero.display()), &j.motivo),
        Err(e) => hecho(que, Resultado::Mal, format!("no se pudo crear: {e:#}"), &j.motivo),
    }
}

fn crear_junction(ruta: &Path, destino: &Path, reemplazar: bool) -> Result<()> {
    if reemplazar {
        // Quita solo el enlace: lo de dentro es del destino.
        junction::delete(ruta)?;
        std::fs::remove_dir(ruta)?;
    }
    if let Some(padre) = ruta.parent() {
        std::fs::create_dir_all(padre)?;
    }
    junction::create(destino, ruta)?;
    Ok(())
}

fn clave_entorno(escribir: bool) -> std::io::Result<winreg::RegKey> {
    use winreg::{RegKey, enums::*};
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    if escribir { hkcu.open_subkey_with_flags("Environment", KEY_READ | KEY_WRITE) } else { hkcu.open_subkey("Environment") }
}

fn variable(r: &Raiz, v: &Variable, arreglar: bool) -> Comprobacion {
    let quiero = v.valor.as_deref().map(|x| r.expandir(x));
    let hay: Option<String> = clave_entorno(false).ok().and_then(|k| k.get_value::<String, _>(&v.nombre).ok());
    let mostrar = |x: &Option<String>| x.clone().unwrap_or_else(|| "(no existe)".into());
    if hay == quiero {
        return hecho(v.nombre.clone(), Resultado::Bien, mostrar(&quiero), &v.motivo);
    }
    if !arreglar {
        return hecho(v.nombre.clone(), Resultado::Mal, format!("{} (debería ser {})", mostrar(&hay), mostrar(&quiero)), &v.motivo);
    }
    let res = clave_entorno(true).and_then(|k| match &quiero {
        Some(x) => k.set_value(&v.nombre, x),
        None => k.delete_value(&v.nombre),
    });
    match res {
        Ok(()) => hecho(v.nombre.clone(), Resultado::Arreglado, format!("{} (antes {})", mostrar(&quiero), mostrar(&hay)), &v.motivo),
        Err(e) => hecho(v.nombre.clone(), Resultado::Mal, format!("no se pudo cambiar: {e}"), &v.motivo),
    }
}

/// Que el Explorador (y lo que se abra desde él) vea las variables nuevas sin cerrar la sesión.
fn avisar_cambio_de_variables() {
    use windows_sys::Win32::UI::WindowsAndMessaging::{HWND_BROADCAST, SMTO_ABORTIFHUNG, SendMessageTimeoutW, WM_SETTINGCHANGE};
    let texto: Vec<u16> = "Environment\0".encode_utf16().collect();
    let mut res = 0usize;
    // SAFETY: mensaje estándar a todas las ventanas, con un texto terminado en cero que vive durante la llamada.
    unsafe { SendMessageTimeoutW(HWND_BROADCAST, WM_SETTINGCHANGE, 0, texto.as_ptr() as isize, SMTO_ABORTIFHUNG, 2000, &mut res) };
}

fn ajuste(r: &Raiz, a: &Ajuste, arreglar: bool) -> Comprobacion {
    let archivo = r.ruta(&a.archivo);
    let quiero = r.expandir(&a.valor);
    let que = format!("{} : {}", archivo.display(), a.clave);
    if !archivo.is_file() {
        return hecho(que, Resultado::Aviso, "el archivo no existe (lo crea el programa)".into(), &a.motivo);
    }
    let leer = || -> Result<Value> { Ok(serde_json::from_str(std::fs::read_to_string(&archivo)?.trim_start_matches('\u{feff}'))?) };
    let mut json = match leer() {
        Ok(j) => j,
        Err(e) => return hecho(que, Resultado::Mal, format!("no se puede leer: {e:#}"), &a.motivo),
    };
    let hay = json.get(&a.clave).and_then(Value::as_str).map(str::to_string);
    if hay.as_deref() == Some(quiero.as_str()) {
        return hecho(que, Resultado::Bien, quiero, &a.motivo);
    }
    let antes = hay.unwrap_or_else(|| "(no está)".into());
    if !arreglar {
        return hecho(que, Resultado::Mal, format!("{antes} (debería ser {quiero})"), &a.motivo);
    }
    let res = (|| -> Result<()> {
        let Some(obj) = json.as_object_mut() else { bail!("no es un objeto JSON") };
        std::fs::copy(&archivo, archivo.with_extension("json.bak-entorno"))?;
        obj.insert(a.clave.clone(), Value::String(quiero.clone()));
        std::fs::write(&archivo, serde_json::to_string_pretty(&json)? + "\n")?;
        Ok(())
    })();
    match res {
        Ok(()) => hecho(que, Resultado::Arreglado, format!("{quiero} (antes {antes})"), &a.motivo),
        Err(e) => hecho(que, Resultado::Mal, format!("no se pudo cambiar: {e:#}"), &a.motivo),
    }
}

/// Si falta, se copia. Si está pero es distinto, puede llevar cambios del usuario: solo se cambia con `a_mano` (no al
/// arrancar), y guardando el que había.
fn copia(r: &Raiz, a: &Archivo, arreglar: bool, a_mano: bool) -> Comprobacion {
    let ruta = r.ruta(&a.ruta);
    let que = ruta.display().to_string();
    let origen = r.repo.join(&a.origen);
    let Ok(quiero) = std::fs::read(&origen) else {
        return hecho(que, Resultado::Mal, format!("no existe {}", origen.display()), &a.motivo);
    };
    if !ruta.parent().is_some_and(Path::is_dir) {
        return hecho(que, Resultado::Aviso, "no existe su carpeta (la crea el programa)".into(), &a.motivo);
    }
    // Los saltos de línea no cuentan: git los puede cambiar en el repo.
    let sin_cr = |b: &[u8]| b.iter().copied().filter(|c| *c != b'\r').collect::<Vec<_>>();
    let hay = std::fs::read(&ruta).ok();
    if hay.as_ref().is_some_and(|h| sin_cr(h) == sin_cr(&quiero)) {
        return hecho(que, Resultado::Bien, format!("igual que {}", a.origen), &a.motivo);
    }
    let existe = ruta.exists();
    if !arreglar || (existe && !a_mano) {
        let t = if existe { format!("es distinto de {}: «Revisar y arreglar» lo cambia y guarda el que hay", a.origen) } else { "no existe".into() };
        return hecho(que, Resultado::Mal, t, &a.motivo);
    }
    let res = (|| -> Result<()> {
        if existe {
            std::fs::copy(&ruta, format!("{}.bak-entorno", ruta.display()))?;
        }
        Ok(std::fs::write(&ruta, &quiero)?)
    })();
    match res {
        Ok(()) => hecho(que, Resultado::Arreglado, format!("{} {}", if existe { "cambiado por" } else { "copiado de" }, a.origen), &a.motivo),
        Err(e) => hecho(que, Resultado::Mal, format!("no se pudo copiar: {e:#}"), &a.motivo),
    }
}

/// Por la que se sabe que un `desktop.ini` es de K-Lab.
const FIRMA_INI: &str = "; Lo pone K-Lab (entorno.json, carpetas)";

/// El nombre del icono dentro de la carpeta: `klab-<huella>.ico`. Cambia con el icono porque el Explorador guarda el
/// dibujo por la ruta del archivo, y con el mismo nombre seguiría enseñando el viejo.
fn nombre_icono(icono: &[u8]) -> String {
    let h = icono.iter().fold(0x811c_9dc5u32, |h, b| (h ^ *b as u32).wrapping_mul(0x0100_0193));
    format!("klab-{h:08x}.ico")
}

fn desktop_ini(icono: &str) -> String {
    format!("[.ShellClassInfo]\r\nIconResource={icono},0\r\n{FIRMA_INI}\r\n")
}

/// Los iconos que K-Lab ha ido dejando en una carpeta.
fn iconos_puestos(carpeta: &Path) -> Vec<PathBuf> {
    std::fs::read_dir(carpeta)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| {
            let n = e.file_name().to_string_lossy().to_lowercase();
            n == "klab.ico" || (n.starts_with("klab-") && n.ends_with(".ico"))
        })
        .map(|e| e.path())
        .collect()
}

fn carpeta(r: &Raiz, c: &CarpetaConIcono, arreglar: bool) -> Comprobacion {
    use crate::atributos::{OCULTO_SISTEMA, SOLO_LECTURA, atributos, avisar_explorador, poner_atributos};
    let ruta = r.ruta(&c.ruta);
    let que = ruta.display().to_string();
    let origen = r.repo.join(&c.icono);
    let Ok(icono) = std::fs::read(&origen) else {
        return hecho(que, Resultado::Mal, format!("no existe el icono {}", origen.display()), &c.motivo);
    };
    let ini = ruta.join("desktop.ini");
    let nombre = nombre_icono(&icono);
    let dentro = ruta.join(&nombre);
    let hay_ini = std::fs::read(&ini).ok().map(|b| String::from_utf8_lossy(&b).into_owned());
    if hay_ini.as_deref().is_some_and(|t| !t.contains(FIRMA_INI)) {
        return hecho(que, Resultado::Mal, "ya tiene su propio desktop.ini: no se toca".into(), &c.motivo);
    }
    let bien_ini = hay_ini.as_deref() == Some(desktop_ini(&nombre).as_str());
    let bien_icono = std::fs::read(&dentro).is_ok_and(|b| b == icono);
    let bien_atributo = atributos(&ruta).is_some_and(|a| a & SOLO_LECTURA != 0);
    if ruta.is_dir() && bien_ini && bien_icono && bien_atributo {
        return hecho(que, Resultado::Bien, format!("icono {}", c.icono), &c.motivo);
    }
    let falta = if !ruta.is_dir() { "no existe la carpeta" } else if !bien_icono || !bien_ini { "le falta el icono" } else { "el Explorador no lee su desktop.ini" };
    if !arreglar {
        return hecho(que, Resultado::Mal, falta.into(), &c.motivo);
    }
    let res = (|| -> Result<()> {
        std::fs::create_dir_all(&ruta)?;
        // Un archivo oculto y de sistema no se puede sobrescribir: primero se le quitan los atributos.
        if ini.exists() {
            poner_atributos(&ini, 0)?;
        }
        for viejo in iconos_puestos(&ruta) {
            poner_atributos(&viejo, 0)?;
            std::fs::remove_file(viejo)?;
        }
        std::fs::write(&dentro, &icono)?;
        std::fs::write(&ini, desktop_ini(&nombre))?;
        poner_atributos(&dentro, OCULTO_SISTEMA)?;
        poner_atributos(&ini, OCULTO_SISTEMA)?;
        // Una carpeta con desktop.ini tiene que ser de solo lectura (o de sistema) para que el Explorador lo lea.
        poner_atributos(&ruta, atributos(&ruta).unwrap_or(0) | SOLO_LECTURA)?;
        avisar_explorador(&ruta);
        Ok(())
    })();
    match res {
        Ok(()) => hecho(que, Resultado::Arreglado, format!("icono {} ({falta})", c.icono), &c.motivo),
        Err(e) => hecho(que, Resultado::Mal, format!("no se pudo poner el icono: {e:#}"), &c.motivo),
    }
}

/// La firma que K-Lab pone en la descripción de la regla: si la configuración cambia, la firma no cuadra y se rehace.
fn firma(c: &Regla) -> String {
    format!("K-Lab: TCP {}, perfil {}, desde {}", c.puerto, c.perfil, c.remoto.as_deref().unwrap_or("cualquiera"))
}

/// `None` si no existe; si existe, si lleva la firma de la configuración que se pide.
fn estado_regla(c: &Regla) -> Option<bool> {
    use std::os::windows::process::CommandExt;
    let o = std::process::Command::new("netsh")
        .args(["advfirewall", "firewall", "show", "rule"])
        .arg(format!("name={}", c.nombre))
        .arg("verbose")
        .creation_flags(0x0800_0000)
        .output()
        .ok()?;
    o.status.success().then(|| String::from_utf8_lossy(&o.stdout).contains(&firma(c)))
}

fn regla(c: &Regla, arreglar: bool) -> Comprobacion {
    let desde = c.remoto.as_deref().map_or(String::new(), |r| format!(", desde {r}"));
    let que = format!("{} (entrada TCP {}, perfil {}{desde})", c.nombre, c.puerto, c.perfil);
    let hay = estado_regla(c);
    if hay == Some(true) {
        return hecho(que, Resultado::Bien, "existe".into(), &c.motivo);
    }
    let falta = if hay.is_none() { "no existe" } else { "existe con otra configuración" };
    if !arreglar {
        return hecho(que, Resultado::Mal, format!("{falta}: «Revisar y arreglar» la rehace (pide permiso de administrador)"), &c.motivo);
    }
    // netsh como administrador (Windows enseña su aviso), y se espera a que acabe. Si ya existía, se quita antes.
    let nombre = c.nombre.replace('"', "");
    let anadir = format!(
        "netsh advfirewall firewall add rule name=\"{nombre}\" dir=in action=allow protocol=TCP localport={} profile={} remoteip={} description=\"{}\"",
        c.puerto,
        c.perfil,
        c.remoto.as_deref().unwrap_or("any"),
        firma(c)
    );
    let orden = if hay.is_some() { format!("netsh advfirewall firewall delete rule name=\"{nombre}\" & {anadir}") } else { anadir };
    let res = std::process::Command::new("powershell.exe")
        .args(["-NoProfile", "-Command", &format!("Start-Process cmd -Verb RunAs -Wait -WindowStyle Hidden -ArgumentList '/c {}'", orden.replace('\'', "''"))])
        .output();
    if estado_regla(c) == Some(true) {
        hecho(que, Resultado::Arreglado, if hay.is_some() { "rehecha con la configuración nueva".into() } else { "creada".into() }, &c.motivo)
    } else {
        let por = res.map_or_else(|e| e.to_string(), |_| "se canceló el permiso de administrador".into());
        hecho(que, Resultado::Mal, format!("no se pudo {}: {por}", if hay.is_some() { "rehacer" } else { "crear" }), &c.motivo)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn raiz_de_prueba() -> (tempfile::TempDir, Raiz) {
        let t = tempfile::tempdir().unwrap();
        let repo = t.path().join("K-Lab");
        std::fs::create_dir_all(repo.join("programas")).unwrap();
        let r = Raiz::de_repo(repo).unwrap();
        (t, r)
    }

    #[test]
    fn crea_el_junction_que_falta_y_no_toca_una_carpeta_de_verdad() {
        let (_t, r) = raiz_de_prueba();
        std::fs::create_dir_all(r.raiz.join("Modelos").join("Bonsai")).unwrap();
        std::fs::write(r.raiz.join("Modelos").join("Bonsai").join("m.gguf"), "x").unwrap();
        std::fs::create_dir_all(r.raiz.join("Real")).unwrap();
        std::fs::write(
            r.repo.join("entorno.json"),
            r#"{ "junctions": [
                { "ruta": "{raiz}\\Texto\\Bonsai\\models", "destino": "{raiz}\\Modelos\\Bonsai" },
                { "ruta": "{raiz}\\Real", "destino": "{raiz}\\Modelos\\Bonsai" } ] }"#,
        )
        .unwrap();
        let antes = revisar(&r, false, false).unwrap();
        assert_eq!(antes[0].resultado, Resultado::Mal);
        let hecho = revisar(&r, true, false).unwrap();
        assert_eq!(hecho[0].resultado, Resultado::Arreglado, "{}", hecho[0].detalle);
        assert!(r.raiz.join("Texto").join("Bonsai").join("models").join("m.gguf").is_file());
        assert_eq!(hecho[1].resultado, Resultado::Mal);
        assert!(r.raiz.join("Real").is_dir());
        assert_eq!(revisar(&r, true, false).unwrap()[0].resultado, Resultado::Bien);
    }

    #[test]
    fn dentro_por_carpetas_y_no_por_letras() {
        let d = |a: &str, b: &str| dentro_de(Path::new(a), Path::new(b));
        assert!(d(r"C:\App\Bin\0.1", r"c:\app\bin") && d(r"C:\app", r"C:\APP"));
        assert!(!d(r"C:\app\binario\x", r"C:\app\bin") && !d(r"C:\app", r"C:\app\bin"));
    }

    #[test]
    fn corrige_un_ajuste_json_guardando_copia() {
        let (_t, r) = raiz_de_prueba();
        let ajustes = r.raiz.join("settings.json");
        std::fs::write(&ajustes, r#"{ "data_dir": "E:\\viejo", "otro": 1 }"#).unwrap();
        std::fs::write(r.repo.join("entorno.json"), r#"{ "ajustes_json": [ { "archivo": "{raiz}\\settings.json", "clave": "data_dir", "valor": "{raiz}\\Modelos" } ] }"#).unwrap();
        let c = &revisar(&r, true, false).unwrap()[0];
        assert_eq!(c.resultado, Resultado::Arreglado);
        let j: Value = serde_json::from_str(&std::fs::read_to_string(&ajustes).unwrap()).unwrap();
        assert_eq!(j["data_dir"], r.raiz.join("Modelos").to_string_lossy().as_ref());
        assert_eq!(j["otro"], 1);
        assert!(r.raiz.join("settings.json.bak-entorno").is_file());
    }

    #[test]
    fn copia_un_archivo_y_respeta_el_cambiado_al_arrancar() {
        let (_t, r) = raiz_de_prueba();
        std::fs::write(r.repo.join("a.css"), "a\nb").unwrap();
        std::fs::create_dir_all(r.raiz.join("P")).unwrap();
        std::fs::write(r.repo.join("entorno.json"), r#"{ "archivos": [ { "ruta": "{raiz}\\P\\u.css", "origen": "a.css" }, { "ruta": "{raiz}\\No\\u.css", "origen": "a.css" } ] }"#).unwrap();
        let f = r.raiz.join("P").join("u.css");
        let c = revisar(&r, true, false).unwrap();
        assert_eq!((c[0].resultado, c[1].resultado), (Resultado::Arreglado, Resultado::Aviso));
        std::fs::write(&f, "a\r\nb").unwrap();
        assert_eq!(revisar(&r, true, false).unwrap()[0].resultado, Resultado::Bien);
        std::fs::write(&f, "mio").unwrap();
        assert_eq!(revisar(&r, true, false).unwrap()[0].resultado, Resultado::Mal);
        assert_eq!(std::fs::read_to_string(&f).unwrap(), "mio");
        assert_eq!(revisar(&r, true, true).unwrap()[0].resultado, Resultado::Arreglado);
        assert_eq!(std::fs::read_to_string(&f).unwrap(), "a\nb");
        assert_eq!(std::fs::read_to_string(r.raiz.join("P").join("u.css.bak-entorno")).unwrap(), "mio");
        assert!(guardar(&r, "archivos", None, Some(serde_json::json!({ "ruta": "x", "origen": "..\\fuera" }))).is_err());
    }

    #[test]
    fn el_entorno_del_repo_se_lee() {
        let repo = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap().to_path_buf();
        let e = leer(&Raiz::de_repo(repo).unwrap()).unwrap();
        assert!(!e.junctions.is_empty() && !e.variables_usuario.is_empty());
    }

    #[test]
    fn edita_una_lista_y_rechaza_lo_que_no_vale() {
        let (_t, r) = raiz_de_prueba();
        std::fs::write(r.repo.join("entorno.json"), r#"{ "_que_es": "x", "variables_usuario": [ { "nombre": "A", "valor": "1" } ] }"#).unwrap();
        guardar(&r, "variables_usuario", None, Some(serde_json::json!({ "nombre": "B", "valor": null, "motivo": "" }))).unwrap();
        guardar(&r, "variables_usuario", Some(0), Some(serde_json::json!({ "nombre": "A", "valor": "2" }))).unwrap();
        assert!(guardar(&r, "variables_usuario", None, Some(serde_json::json!({ "nombre": "C D", "valor": "1" }))).is_err());
        assert!(guardar(&r, "variables_usuario", None, Some(serde_json::json!({ "nombre": "C", "valor": "1", "otro": 1 }))).is_err());
        assert!(guardar(&r, "inventada", None, Some(serde_json::json!({}))).is_err());
        let v = crudo(&r).unwrap();
        assert_eq!(v["_que_es"], "x");
        assert_eq!(v["variables_usuario"][0]["valor"], "2");
        assert_eq!(v["variables_usuario"][1], serde_json::json!({ "nombre": "B", "valor": null }));
        guardar(&r, "variables_usuario", Some(0), None).unwrap();
        assert_eq!(leer(&r).unwrap().variables_usuario.len(), 1);
        let texto = std::fs::read_to_string(r.repo.join("entorno.json")).unwrap();
        assert!(texto.contains("\n    { \"nombre\": \"B\", \"valor\": null }\n"), "{texto}");
    }

    #[test]
    fn pone_el_icono_de_una_carpeta_y_respeta_un_desktop_ini_ajeno() {
        let (_t, r) = raiz_de_prueba();
        std::fs::write(r.repo.join("a.ico"), "icono").unwrap();
        std::fs::create_dir_all(r.raiz.join("Ajena")).unwrap();
        std::fs::write(r.raiz.join("Ajena").join("desktop.ini"), "[.ShellClassInfo]\r\nIconResource=suyo.ico,0\r\n").unwrap();
        std::fs::write(
            r.repo.join("entorno.json"),
            r#"{ "carpetas": [ { "ruta": "{raiz}\\Audio", "icono": "a.ico" }, { "ruta": "{raiz}\\Ajena", "icono": "a.ico" } ] }"#,
        )
        .unwrap();
        assert_eq!(revisar(&r, false, false).unwrap()[0].resultado, Resultado::Mal);
        let c = revisar(&r, true, false).unwrap();
        assert_eq!(c[0].resultado, Resultado::Arreglado, "{}", c[0].detalle);
        assert_eq!(c[1].resultado, Resultado::Mal);
        let puesto = || iconos_puestos(&r.raiz.join("Audio")).iter().map(|f| std::fs::read_to_string(f).unwrap()).collect::<Vec<_>>();
        assert_eq!(puesto(), ["icono"]);
        // Con el icono cambiado en el repo, se vuelve a copiar aunque el de dentro esté oculto.
        assert_eq!(revisar(&r, true, false).unwrap()[0].resultado, Resultado::Bien);
        std::fs::write(r.repo.join("a.ico"), "otro").unwrap();
        assert_eq!(revisar(&r, true, false).unwrap()[0].resultado, Resultado::Arreglado);
        assert_eq!(puesto(), ["otro"]);
        crate::atributos::poner_atributos(&r.raiz.join("Audio"), 0).unwrap();
    }

    #[test]
    fn cambia_un_junction_cuyo_destino_ya_no_existe() {
        let (_t, r) = raiz_de_prueba();
        let viejo = r.raiz.join("Viejo");
        std::fs::create_dir_all(&viejo).unwrap();
        std::fs::create_dir_all(r.raiz.join("Nuevo")).unwrap();
        junction::create(&viejo, r.raiz.join("Enlace")).unwrap();
        std::fs::remove_dir(&viejo).unwrap();
        std::fs::write(r.repo.join("entorno.json"), r#"{ "junctions": [ { "ruta": "{raiz}\\Enlace", "destino": "{raiz}\\Nuevo" } ] }"#).unwrap();
        let c = &revisar(&r, true, false).unwrap()[0];
        assert_eq!(c.resultado, Resultado::Arreglado, "{}", c.detalle);
        assert!(misma_ruta(&junction::get_target(r.raiz.join("Enlace")).unwrap(), &r.raiz.join("Nuevo")));
    }
}
