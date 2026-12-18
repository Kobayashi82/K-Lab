//! Las direcciones IPv4 de este PC con el nombre de su tarjeta de red, leídas de Windows (también las de túneles como
//! WireGuard, que otras librerías no ven).

use std::net::Ipv4Addr;

use windows_sys::Win32::NetworkManagement::IpHelper::{ConvertInterfaceIndexToLuid, ConvertInterfaceLuidToAlias, GetIpAddrTable};
use windows_sys::Win32::NetworkManagement::Ndis::NET_LUID_LH;

use crate::estado::tabla;

/// Cada dirección IPv4 con el nombre de su tarjeta («Ethernet», «PADRE»...), sin la de este mismo PC ni las de
/// autoconfiguración (169.254.x.x).
pub fn direcciones() -> Vec<(String, Ipv4Addr)> {
    // MIB_IPADDRTABLE = número de filas y filas de 6 u32: dirección, índice de la tarjeta, máscara, difusión, tamaño
    // de reensamblado y dos u16.
    let Some(t) = tabla(|b, n| unsafe { GetIpAddrTable(b.cast(), n, 1) }) else { return Vec::new() };
    t[1..]
        .chunks_exact(6)
        .take(t[0] as usize)
        .filter_map(|fila| {
            // La dirección va en el orden de la red: el primer byte en memoria es el primero de la IP.
            let ip = Ipv4Addr::from(fila[0].to_ne_bytes());
            (!ip.is_loopback() && !ip.is_link_local() && !ip.is_unspecified()).then(|| (nombre(fila[1]).unwrap_or_else(|| format!("Tarjeta {}", fila[1])), ip))
        })
        .collect()
}

fn nombre(indice: u32) -> Option<String> {
    // SAFETY: NET_LUID_LH es un entero de 64 bits; el cero es un valor válido que la llamada rellena.
    let mut luid: NET_LUID_LH = unsafe { std::mem::zeroed() };
    // SAFETY: puntero válido a la variable de arriba.
    if unsafe { ConvertInterfaceIndexToLuid(indice, &mut luid) } != 0 {
        return None;
    }
    let mut buf = [0u16; 257];
    // SAFETY: búfer con su longitud en caracteres.
    if unsafe { ConvertInterfaceLuidToAlias(&luid, buf.as_mut_ptr(), buf.len()) } != 0 {
        return None;
    }
    let n = buf.iter().position(|c| *c == 0).unwrap_or(buf.len());
    Some(String::from_utf16_lossy(&buf[..n]))
}

#[cfg(test)]
mod tests {
    #[test]
    fn lista_las_direcciones_con_nombre() {
        for (nombre, ip) in super::direcciones() {
            assert!(!nombre.is_empty());
            assert!(!ip.is_loopback());
        }
    }
}
