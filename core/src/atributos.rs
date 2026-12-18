//! Atributos de archivos y carpetas de Windows, y el aviso al Explorador para que vuelva a leer una carpeta.

use std::os::windows::ffi::OsStrExt;
use std::path::Path;

use anyhow::{Result, bail};
use windows_sys::Win32::Storage::FileSystem::{
    FILE_ATTRIBUTE_HIDDEN, FILE_ATTRIBUTE_NORMAL, FILE_ATTRIBUTE_READONLY, FILE_ATTRIBUTE_SYSTEM, GetFileAttributesW, INVALID_FILE_ATTRIBUTES,
    SetFileAttributesW,
};
use windows_sys::Win32::UI::Shell::{SHCNE_UPDATEDIR, SHCNE_UPDATEITEM, SHCNF_FLUSHNOWAIT, SHCNF_PATHW, SHChangeNotify};

pub const SOLO_LECTURA: u32 = FILE_ATTRIBUTE_READONLY;
pub const OCULTO_SISTEMA: u32 = FILE_ATTRIBUTE_HIDDEN | FILE_ATTRIBUTE_SYSTEM;

fn ancha(p: &Path) -> Vec<u16> {
    p.as_os_str().encode_wide().chain(Some(0)).collect()
}

/// Los atributos, o `None` si no existe.
pub fn atributos(p: &Path) -> Option<u32> {
    // SAFETY: texto terminado en cero que vive durante la llamada.
    let a = unsafe { GetFileAttributesW(ancha(p).as_ptr()) };
    (a != INVALID_FILE_ATTRIBUTES).then_some(a)
}

/// Cambia los atributos (`0`: ninguno).
pub fn poner_atributos(p: &Path, a: u32) -> Result<()> {
    // SAFETY: como en `atributos`.
    if unsafe { SetFileAttributesW(ancha(p).as_ptr(), if a == 0 { FILE_ATTRIBUTE_NORMAL } else { a }) } == 0 {
        bail!("no se pueden cambiar los atributos de {}: {}", p.display(), std::io::Error::last_os_error());
    }
    Ok(())
}

/// Que el Explorador vuelva a leer la carpeta (su icono) sin reiniciarlo.
pub fn avisar_explorador(carpeta: &Path) {
    let w = ancha(carpeta);
    // SAFETY: ruta terminada en cero que vive durante las llamadas; FLUSHNOWAIT no espera a nadie.
    unsafe {
        SHChangeNotify(SHCNE_UPDATEITEM as i32, SHCNF_PATHW | SHCNF_FLUSHNOWAIT, w.as_ptr().cast(), std::ptr::null());
        SHChangeNotify(SHCNE_UPDATEDIR as i32, SHCNF_PATHW | SHCNF_FLUSHNOWAIT, w.as_ptr().cast(), std::ptr::null());
    }
}
