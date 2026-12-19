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

/// El proceso que escucha en un puerto de este PC.
pub fn pid_que_escucha(en: u16) -> Option<u32> {
    use windows_sys::Win32::NetworkManagement::IpHelper::{GetExtendedTcpTable, TCP_TABLE_OWNER_PID_LISTENER};
    use windows_sys::Win32::Networking::WinSock::{AF_INET, AF_INET6};
    let puerto = |x: u32| u16::from_be(x as u16);
    // SAFETY: `tabla` da un búfer alineado y con su tamaño.
    let leer = |familia: u16| tabla(|b, n| unsafe { GetExtendedTcpTable(b.cast(), n, 0, familia.into(), TCP_TABLE_OWNER_PID_LISTENER, 0) });
    let cuatro = leer(AF_INET).and_then(|t| t[1..].chunks_exact(6).take(t[0] as usize).find(|f| puerto(f[2]) == en).map(|f| f[5]));
    cuatro.or_else(|| leer(AF_INET6)?.split_first().and_then(|(n, t)| t.chunks_exact(14).take(*n as usize).find(|f| puerto(f[5]) == en).map(|f| f[13])))
}

/// El proceso de este PC que tiene abierta una conexión a un puerto de este mismo PC, por el puerto del que sale.
pub fn pid_de_conexion(desde: u16, hacia: u16) -> Option<u32> {
    use windows_sys::Win32::NetworkManagement::IpHelper::{GetExtendedTcpTable, TCP_TABLE_OWNER_PID_CONNECTIONS};
    use windows_sys::Win32::Networking::WinSock::{AF_INET, AF_INET6};
    let puerto = |x: u32| u16::from_be(x as u16);
    // SAFETY: `tabla` da un búfer alineado y con su tamaño.
    let leer = |familia: u16| tabla(|b, n| unsafe { GetExtendedTcpTable(b.cast(), n, 0, familia.into(), TCP_TABLE_OWNER_PID_CONNECTIONS, 0) });
    // IPv4: filas de 6 u32: estado, ip y puerto de aquí, ip y puerto de allí, proceso.
    let cuatro = leer(AF_INET).and_then(|t| t[1..].chunks_exact(6).take(t[0] as usize).find(|f| puerto(f[2]) == desde && puerto(f[4]) == hacia).map(|f| f[5]));
    // IPv6: filas de 14 u32: ip (4), ámbito y puerto de aquí; ip (4), ámbito y puerto de allí; estado y proceso.
    cuatro.or_else(|| leer(AF_INET6)?.split_first().and_then(|(n, t)| t.chunks_exact(14).take(*n as usize).find(|f| puerto(f[5]) == desde && puerto(f[11]) == hacia).map(|f| f[13])))
}

/// Las conexiones abiertas ahora mismo a un puerto de este PC: de dónde viene cada una (su puerto).
pub fn conexiones_a(hacia: u16) -> Vec<u16> {
    use windows_sys::Win32::NetworkManagement::IpHelper::{GetExtendedTcpTable, MIB_TCP_STATE_ESTAB, TCP_TABLE_OWNER_PID_CONNECTIONS};
    use windows_sys::Win32::Networking::WinSock::{AF_INET, AF_INET6};
    let puerto = |x: u32| u16::from_be(x as u16);
    // SAFETY: `tabla` da un búfer alineado y con su tamaño.
    let leer = |familia: u16| tabla(|b, n| unsafe { GetExtendedTcpTable(b.cast(), n, 0, familia.into(), TCP_TABLE_OWNER_PID_CONNECTIONS, 0) }).unwrap_or_else(|| vec![0]);
    let abierta = |estado: u32| estado == MIB_TCP_STATE_ESTAB as u32;
    // Las mismas filas que arriba, vistas desde quien escucha.
    let (cuatro, seis) = (leer(AF_INET), leer(AF_INET6));
    let cuatro = cuatro[1..].chunks_exact(6).take(cuatro[0] as usize).filter(|f| abierta(f[0]) && puerto(f[2]) == hacia).map(|f| puerto(f[4]));
    cuatro.chain(seis[1..].chunks_exact(14).take(seis[0] as usize).filter(|f| abierta(f[12]) && puerto(f[5]) == hacia).map(|f| puerto(f[11]))).collect()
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
    fn sabe_de_quien_es_una_conexion() {
        for ip in ["127.0.0.1", "::1"] {
            let l = std::net::TcpListener::bind((ip, 0)).unwrap();
            let c = std::net::TcpStream::connect(l.local_addr().unwrap()).unwrap();
            let (desde, hacia) = (c.local_addr().unwrap().port(), l.local_addr().unwrap().port());
            assert_eq!(super::pid_de_conexion(desde, hacia), Some(std::process::id()), "{ip}");
            assert_eq!(super::pid_de_conexion(hacia, 1), None);
            assert_eq!(super::conexiones_a(hacia), [desde], "{ip}");
            assert_eq!(super::pid_que_escucha(hacia), Some(std::process::id()), "{ip}");
        }
    }

    #[test]
    fn lista_las_direcciones_con_nombre() {
        for (nombre, ip) in super::direcciones() {
            assert!(!nombre.is_empty());
            assert!(!ip.is_loopback());
        }
    }
}
