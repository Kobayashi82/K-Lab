//! Lo que K-Lab guarda de este PC, fuera de git (`datos\` en el repo): las preferencias (la forma de arrancar elegida
//! de cada programa, la dirección de K-Lab desde fuera) y las imágenes que se eligen para los programas.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail, ensure};
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use klab_core::hueco::Nivel;
use klab_core::manifiesto::Carpeta;
use klab_core::{Programa, Raiz};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Preferencias {
    /// La forma de arrancar elegida de cada programa (su posición en `arrancar`).
    pub arrancar: BTreeMap<String, usize>,
    /// La dirección de K-Lab desde fuera de casa (KobaNet), para enseñarla.
    pub remota: Option<String>,
    /// Cómo se dejó la ventana.
    pub ventana: Option<crate::ventana::Sitio>,
    /// El texto de cada categoría, si se ha cambiado.
    pub categorias: BTreeMap<String, String>,
    /// Lo cambiado de cada programa desde K-Lab: manda sobre su manifiesto.
    pub programas: BTreeMap<String, Cambios>,
    /// Las notificaciones de Windows que se quieren.
    pub notificaciones: crate::notificar::Cuales,
    /// Los minutos sin uso tras los que se cierra lo que ha abierto K-Lab; 0, nunca.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cerrar_min: Option<u32>,
}

/// Lo que se puede cambiar de un programa desde K-Lab, sin tocar su manifiesto (que está en git).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Cambios {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub descripcion: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub carpetas: Option<Vec<Carpeta>>,
    /// Para hacer sitio en la gráfica (hueco.rs). Sin nada, normal.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub prioridad: Option<Nivel>,
    /// Suelta sus modelos tras estos minutos sin usarlos; 0, nunca. Sin nada, los motores de voz, lo general, y los demás, nunca.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub liberar_min: Option<u32>,
    /// Si lo ha abierto K-Lab, se cierra tras estos minutos sin usarlo; 0, nunca. Sin nada, lo general (reposo.rs).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cerrar_min: Option<u32>,
}

impl Cambios {
    pub fn vacio(&self) -> bool {
        self.descripcion.is_none() && self.carpetas.is_none() && self.prioridad.is_none() && self.liberar_min.is_none() && self.cerrar_min.is_none()
    }

    /// El programa con lo cambiado encima.
    pub fn aplicar(&self, mut p: Programa) -> Programa {
        if let Some(d) = &self.descripcion {
            p.descripcion = d.clone();
        }
        if let Some(c) = &self.carpetas {
            p.carpetas = c.clone();
        }
        p
    }
}

const IMAGEN_MAX: usize = 2 * 1024 * 1024;
const EXTENSIONES: &[(&str, &str)] = &[("png", "image/png"), ("jpg", "image/jpeg"), ("jpeg", "image/jpeg"), ("webp", "image/webp"), ("svg", "image/svg+xml"), ("ico", "image/x-icon"), ("gif", "image/gif")];

pub struct Datos {
    dir: PathBuf,
}

impl Datos {
    pub fn new(r: &Raiz) -> Self {
        Datos { dir: r.repo.join("datos") }
    }

    fn archivo(&self) -> PathBuf {
        self.dir.join("preferencias.json")
    }

    pub fn preferencias(&self) -> Preferencias {
        std::fs::read_to_string(self.archivo()).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
    }

    pub fn cambiar(&self, f: impl FnOnce(&mut Preferencias)) -> Result<()> {
        let mut p = self.preferencias();
        f(&mut p);
        std::fs::create_dir_all(&self.dir)?;
        let tmp = self.archivo().with_extension("json.tmp");
        std::fs::write(&tmp, serde_json::to_string_pretty(&p)? + "\n")?;
        std::fs::rename(&tmp, self.archivo()).context("no se pudieron guardar las preferencias")?;
        Ok(())
    }

    /// La carpeta de los datos locales (`datos/` del repo, fuera de git).
    pub fn dir(&self) -> &std::path::Path {
        &self.dir
    }

    fn iconos(&self) -> PathBuf {
        self.dir.join("iconos")
    }

    /// La imagen elegida en K-Lab para un programa, si la hay.
    fn icono_propio(&self, id: &str) -> Option<PathBuf> {
        EXTENSIONES.iter().map(|(e, _)| self.iconos().join(format!("{id}.{e}"))).find(|p| p.is_file())
    }

    /// La imagen de un programa: la elegida en K-Lab, la del manifiesto o el icono de su carpeta.
    pub fn icono(&self, p: &Programa, r: &Raiz) -> Option<PathBuf> {
        if let Some(x) = self.icono_propio(&p.id) {
            return Some(x);
        }
        let carpeta = p.carpeta(r);
        if let Some(i) = &p.icono {
            return Some(carpeta.join(i)).filter(|x| x.is_file());
        }
        icono_de_carpeta(&carpeta)
    }

    /// Una marca que cambia cuando cambia la imagen: la interfaz la vuelve a pedir solo entonces.
    pub fn marca_icono(&self, p: &Programa, r: &Raiz) -> Option<String> {
        let x = self.icono(p, r)?;
        let t = std::fs::metadata(&x).and_then(|m| m.modified()).ok()?.duration_since(std::time::UNIX_EPOCH).ok()?.as_secs();
        Some(format!("{t}-{}", x.file_name()?.to_string_lossy()))
    }

    /// La imagen como `data:` URL, que vale igual en la ventana y en la web.
    pub fn icono_url(&self, p: &Programa, r: &Raiz) -> Result<Option<String>> {
        let Some(x) = self.icono(p, r) else { return Ok(None) };
        let bytes = std::fs::read(&x).with_context(|| format!("no se puede leer {}", x.display()))?;
        ensure!(bytes.len() <= IMAGEN_MAX * 2, "la imagen es demasiado grande");
        Ok(Some(format!("data:{};base64,{}", tipo(&x).unwrap_or("image/png"), STANDARD.encode(bytes))))
    }

    /// Guarda la imagen que llega de la interfaz (`data:image/...;base64,...`); sin datos, quita la que hubiera.
    pub fn poner_icono(&self, id: &str, datos: Option<&str>) -> Result<()> {
        if let Some(x) = self.icono_propio(id) {
            std::fs::remove_file(x)?;
        }
        let Some(datos) = datos else { return Ok(()) };
        let Some((cabeza, b64)) = datos.strip_prefix("data:").and_then(|d| d.split_once(";base64,")) else { bail!("no es una imagen") };
        let Some((ext, _)) = EXTENSIONES.iter().find(|(_, m)| *m == cabeza) else { bail!("formato no admitido: usa PNG, JPG, WebP, SVG, GIF o ICO") };
        let bytes = STANDARD.decode(b64.trim()).context("la imagen no se puede leer")?;
        ensure!(bytes.len() <= IMAGEN_MAX, "la imagen pasa de 2 MB");
        std::fs::create_dir_all(self.iconos())?;
        std::fs::write(self.iconos().join(format!("{id}.{ext}")), bytes)?;
        Ok(())
    }
}

fn tipo(p: &Path) -> Option<&'static str> {
    let e = p.extension()?.to_string_lossy().to_lowercase();
    EXTENSIONES.iter().find(|(x, _)| *x == e).map(|(_, m)| *m)
}

/// El icono que Windows enseña para la carpeta (`desktop.ini`, `IconResource=<archivo>,0`), si es una imagen.
fn icono_de_carpeta(carpeta: &Path) -> Option<PathBuf> {
    let bytes = std::fs::read(carpeta.join("desktop.ini")).ok()?;
    // Windows lo escribe en UTF-16 o en ANSI.
    let texto = if bytes.starts_with(&[0xFF, 0xFE]) {
        String::from_utf16_lossy(&bytes[2..].chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect::<Vec<_>>())
    } else {
        String::from_utf8_lossy(&bytes).into_owned()
    };
    let valor = texto.lines().find_map(|l| l.trim().strip_prefix("IconResource=").or_else(|| l.trim().strip_prefix("IconFile=")))?;
    let ruta = valor.rsplit_once(',').map_or(valor, |(r, _)| r).trim();
    let ruta = carpeta.join(klab_core::rutas::expandir_variables(ruta));
    (ruta.is_file() && tipo(&ruta).is_some()).then_some(ruta)
}
