//! Lo que pide `entorno.json`: junctions, variables de usuario y ajustes de otros programas. K-Lab lo revisa al
//! arrancar y rehace lo que falte, para que una instalación de cero o algo borrado sin querer se arregle solo.
//!
//! Nunca borra una carpeta de verdad: un junction solo se crea donde no hay nada, o se cambia si ya era un junction.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::rutas::{Raiz, misma_ruta};

#[derive(Debug, Deserialize)]
pub struct Entorno {
    #[serde(default)]
    pub junctions: Vec<Junction>,
    #[serde(default)]
    pub junctions_temporales: Temporales,
    #[serde(default)]
    pub variables_usuario: Vec<Variable>,
    #[serde(default)]
    pub ajustes_json: Vec<Ajuste>,
    #[serde(default)]
    pub cortafuegos: Vec<Regla>,
}

/// Una regla de entrada del cortafuegos de Windows para un puerto TCP.
#[derive(Debug, Deserialize)]
pub struct Regla {
    pub nombre: String,
    pub puerto: u16,
    /// `private`, `public`, `domain` o varios separados por comas.
    pub perfil: String,
    #[serde(default)]
    pub motivo: String,
}

#[derive(Debug, Default, Deserialize)]
pub struct Temporales {
    #[serde(default)]
    pub lista: Vec<Junction>,
}

#[derive(Debug, Deserialize)]
pub struct Junction {
    pub ruta: String,
    /// Con `solo_comprobar`, `carpeta\*`: basta con que apunte a algo dentro de `carpeta`.
    pub destino: String,
    #[serde(default)]
    pub solo_comprobar: bool,
    #[serde(default)]
    pub motivo: String,
}

#[derive(Debug, Deserialize)]
pub struct Variable {
    pub nombre: String,
    /// `null`: la variable no debe existir.
    pub valor: Option<String>,
    #[serde(default)]
    pub motivo: String,
}

#[derive(Debug, Deserialize)]
pub struct Ajuste {
    pub archivo: String,
    pub clave: String,
    pub valor: String,
    #[serde(default)]
    pub motivo: String,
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
    pub grupo: &'static str,
    pub que: String,
    pub resultado: Resultado,
    pub detalle: String,
    pub motivo: String,
}

pub fn leer(r: &Raiz) -> Result<Entorno> {
    let ruta = r.repo.join("entorno.json");
    let texto = std::fs::read_to_string(&ruta).with_context(|| format!("no se puede leer {}", ruta.display()))?;
    serde_json::from_str(&texto).with_context(|| format!("{} no es válido", ruta.display()))
}

/// Revisa todo; con `arreglar`, rehace lo que falte. Lo que pide ser administrador (el cortafuegos) solo se rehace con
/// `con_admin`, porque saca el aviso de Windows: al arrancar solo se comprueba.
pub fn revisar(r: &Raiz, arreglar: bool, con_admin: bool) -> Result<Vec<Comprobacion>> {
    let e = leer(r)?;
    let mut out = Vec::new();
    for j in &e.junctions {
        out.push(junction(r, j, "Junctions", arreglar));
    }
    for j in &e.junctions_temporales.lista {
        out.push(junction(r, j, "Junctions temporales", arreglar));
    }
    let mut cambio_variables = false;
    for v in &e.variables_usuario {
        let c = variable(r, v, arreglar);
        cambio_variables |= c.resultado == Resultado::Arreglado;
        out.push(c);
    }
    if cambio_variables {
        avisar_cambio_de_variables();
    }
    for a in &e.ajustes_json {
        out.push(ajuste(r, a, arreglar));
    }
    for c in &e.cortafuegos {
        out.push(regla(c, arreglar && con_admin));
    }
    Ok(out)
}

fn hecho(grupo: &'static str, que: String, resultado: Resultado, detalle: String, motivo: &str) -> Comprobacion {
    Comprobacion { grupo, que, resultado, detalle, motivo: motivo.to_string() }
}

/// El destino de un junction, o `None` si no hay nada o no es un junction.
fn destino_de(ruta: &Path) -> Option<PathBuf> {
    if junction::exists(ruta).unwrap_or(false) { junction::get_target(ruta).ok() } else { None }
}

fn junction(r: &Raiz, j: &Junction, grupo: &'static str, arreglar: bool) -> Comprobacion {
    let ruta = r.ruta(&j.ruta);
    let quiero = r.ruta(&j.destino);
    let que = ruta.display().to_string();
    let actual = destino_de(&ruta);
    if j.solo_comprobar {
        let base = quiero.parent().unwrap_or(&quiero).to_path_buf();
        return match actual {
            Some(a) if a.starts_with(&base) || a.to_string_lossy().to_lowercase().starts_with(&base.to_string_lossy().to_lowercase()) => {
                if a.is_dir() { hecho(grupo, que, Resultado::Bien, format!("→ {}", a.display()), &j.motivo) } else { hecho(grupo, que, Resultado::Mal, format!("apunta a {}, que no existe", a.display()), &j.motivo) }
            }
            Some(a) => hecho(grupo, que, Resultado::Mal, format!("apunta a {}, fuera de {}", a.display(), base.display()), &j.motivo),
            None => hecho(grupo, que, Resultado::Mal, format!("debería ser un junction dentro de {} (lo crea el propio programa)", base.display()), &j.motivo),
        };
    }
    if actual.as_deref().is_some_and(|a| misma_ruta(a, &quiero)) {
        return hecho(grupo, que, Resultado::Bien, format!("→ {}", quiero.display()), &j.motivo);
    }
    if actual.is_none() && ruta.symlink_metadata().is_ok() {
        return hecho(grupo, que, Resultado::Mal, "existe y no es un junction: no se toca".into(), &j.motivo);
    }
    if !quiero.is_dir() {
        return hecho(grupo, que, Resultado::Mal, format!("el destino {} no existe", quiero.display()), &j.motivo);
    }
    let antes = actual.as_ref().map_or("no existe".to_string(), |a| format!("apuntaba a {}", a.display()));
    if !arreglar {
        return hecho(grupo, que, Resultado::Mal, format!("debería apuntar a {} ({antes})", quiero.display()), &j.motivo);
    }
    match crear_junction(&ruta, &quiero, actual.is_some()) {
        Ok(()) => hecho(grupo, que, Resultado::Arreglado, format!("→ {} ({antes})", quiero.display()), &j.motivo),
        Err(e) => hecho(grupo, que, Resultado::Mal, format!("no se pudo crear: {e:#}"), &j.motivo),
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
        return hecho("Variables de usuario", v.nombre.clone(), Resultado::Bien, mostrar(&quiero), &v.motivo);
    }
    if !arreglar {
        return hecho("Variables de usuario", v.nombre.clone(), Resultado::Mal, format!("{} (debería ser {})", mostrar(&hay), mostrar(&quiero)), &v.motivo);
    }
    let res = clave_entorno(true).and_then(|k| match &quiero {
        Some(x) => k.set_value(&v.nombre, x),
        None => k.delete_value(&v.nombre),
    });
    match res {
        Ok(()) => hecho("Variables de usuario", v.nombre.clone(), Resultado::Arreglado, format!("{} (antes {})", mostrar(&quiero), mostrar(&hay)), &v.motivo),
        Err(e) => hecho("Variables de usuario", v.nombre.clone(), Resultado::Mal, format!("no se pudo cambiar: {e}"), &v.motivo),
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
        return hecho("Ajustes de otros programas", que, Resultado::Aviso, "el archivo no existe (lo crea el programa)".into(), &a.motivo);
    }
    let leer = || -> Result<Value> { Ok(serde_json::from_str(std::fs::read_to_string(&archivo)?.trim_start_matches('\u{feff}'))?) };
    let mut json = match leer() {
        Ok(j) => j,
        Err(e) => return hecho("Ajustes de otros programas", que, Resultado::Mal, format!("no se puede leer: {e:#}"), &a.motivo),
    };
    let hay = json.get(&a.clave).and_then(Value::as_str).map(str::to_string);
    if hay.as_deref() == Some(quiero.as_str()) {
        return hecho("Ajustes de otros programas", que, Resultado::Bien, quiero, &a.motivo);
    }
    let antes = hay.unwrap_or_else(|| "(no está)".into());
    if !arreglar {
        return hecho("Ajustes de otros programas", que, Resultado::Mal, format!("{antes} (debería ser {quiero})"), &a.motivo);
    }
    let res = (|| -> Result<()> {
        let Some(obj) = json.as_object_mut() else { bail!("no es un objeto JSON") };
        std::fs::copy(&archivo, archivo.with_extension("json.bak-entorno"))?;
        obj.insert(a.clave.clone(), Value::String(quiero.clone()));
        std::fs::write(&archivo, serde_json::to_string_pretty(&json)? + "\n")?;
        Ok(())
    })();
    match res {
        Ok(()) => hecho("Ajustes de otros programas", que, Resultado::Arreglado, format!("{quiero} (antes {antes})"), &a.motivo),
        Err(e) => hecho("Ajustes de otros programas", que, Resultado::Mal, format!("no se pudo cambiar: {e:#}"), &a.motivo),
    }
}

fn existe_regla(nombre: &str) -> bool {
    use std::os::windows::process::CommandExt;
    std::process::Command::new("netsh")
        .args(["advfirewall", "firewall", "show", "rule"])
        .arg(format!("name={nombre}"))
        .creation_flags(0x0800_0000)
        .output()
        .is_ok_and(|o| o.status.success())
}

fn regla(c: &Regla, arreglar: bool) -> Comprobacion {
    let grupo = "Cortafuegos";
    let que = format!("{} (entrada TCP {}, perfil {})", c.nombre, c.puerto, c.perfil);
    if existe_regla(&c.nombre) {
        return hecho(grupo, que, Resultado::Bien, "existe".into(), &c.motivo);
    }
    if !arreglar {
        return hecho(grupo, que, Resultado::Mal, "no existe: «Revisar y arreglar» la crea (pide permiso de administrador)".into(), &c.motivo);
    }
    // netsh como administrador: Windows enseña su aviso y se espera a que acabe.
    let orden = format!(
        "advfirewall firewall add rule name=\"{}\" dir=in action=allow protocol=TCP localport={} profile={}",
        c.nombre.replace('"', ""),
        c.puerto,
        c.perfil
    );
    let res = std::process::Command::new("powershell.exe")
        .args(["-NoProfile", "-Command", &format!("Start-Process netsh -Verb RunAs -Wait -WindowStyle Hidden -ArgumentList '{}'", orden.replace('\'', "''"))])
        .output();
    if existe_regla(&c.nombre) {
        hecho(grupo, que, Resultado::Arreglado, "creada".into(), &c.motivo)
    } else {
        let por = res.map_or_else(|e| e.to_string(), |_| "se canceló el permiso de administrador".into());
        hecho(grupo, que, Resultado::Mal, format!("no se pudo crear: {por}"), &c.motivo)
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
    fn el_entorno_del_repo_se_lee() {
        let repo = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap().to_path_buf();
        let e = leer(&Raiz::de_repo(repo).unwrap()).unwrap();
        assert!(!e.junctions.is_empty() && !e.variables_usuario.is_empty());
    }
}
