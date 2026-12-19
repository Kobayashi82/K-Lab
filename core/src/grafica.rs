//! Lo que usa cada proceso de la gráfica, con los contadores de rendimiento de Windows (los mismos que enseña el
//! Administrador de tareas): «GPU Engine» da el uso de cada motor de la gráfica y «GPU Process Memory», la VRAM
//! dedicada. Los sensores de la gráfica entera (VRAM, temperatura, consumo) los da NVIDIA (NVML).

use std::collections::HashMap;
use std::ptr::null_mut;

use windows_sys::Win32::System::Performance::{
    PDH_CSTATUS_NEW_DATA, PDH_CSTATUS_VALID_DATA, PDH_FMT_COUNTERVALUE_ITEM_W, PDH_FMT_DOUBLE, PDH_HCOUNTER, PDH_HQUERY, PDH_MORE_DATA,
    PdhAddEnglishCounterW, PdhCloseQuery, PdhCollectQueryData, PdhGetFormattedCounterArrayW, PdhOpenQueryW,
};

/// Sin tope del 100 %: la suma de varios motores puede pasar.
const PDH_FMT_NOCAP100: u32 = 0x8000;

/// Lo que usa un proceso de la gráfica.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct UsoGpu {
    /// Uso, en %: el del tipo de motor más ocupado (3D, cómputo, copia...), como el Administrador de tareas.
    pub uso: f32,
    /// Solo el motor 3D, y solo el que descomprime vídeo: distinguen un juego de una película.
    pub tres_d: f32,
    pub video: f32,
    /// VRAM dedicada, en MB.
    pub vram_mb: u64,
    /// RAM que la gráfica usa como VRAM porque no le cabe, en MB.
    pub compartida_mb: u64,
}

/// Una consulta abierta: el uso es un ritmo, así que cada medida cuenta desde la anterior.
pub struct Contadores {
    consulta: PDH_HQUERY,
    motores: PDH_HCOUNTER,
    memoria: PDH_HCOUNTER,
    compartida: PDH_HCOUNTER,
    tarjetas: PDH_HCOUNTER,
}

// SAFETY: los identificadores de PDH valen en cualquier hilo; aquí siempre se usan detrás de un Mutex.
unsafe impl Send for Contadores {}

impl Contadores {
    /// `None` si Windows no tiene estos contadores (sin gráfica o sin controlador WDDM 2).
    pub fn abrir() -> Option<Self> {
        let mut consulta: PDH_HQUERY = null_mut();
        // SAFETY: sin origen de datos (los contadores en vivo) y un puntero válido para la consulta.
        if unsafe { PdhOpenQueryW(std::ptr::null(), 0, &mut consulta) } != 0 {
            return None;
        }
        let anadir = |ruta: &str| {
            let w: Vec<u16> = ruta.encode_utf16().chain([0]).collect();
            let mut c: PDH_HCOUNTER = null_mut();
            // SAFETY: consulta abierta, texto terminado en cero que vive durante la llamada.
            (unsafe { PdhAddEnglishCounterW(consulta, w.as_ptr(), 0, &mut c) } == 0).then_some(c)
        };
        match (
            anadir(r"\GPU Engine(*)\Utilization Percentage"),
            anadir(r"\GPU Process Memory(*)\Dedicated Usage"),
            anadir(r"\GPU Process Memory(*)\Shared Usage"),
            anadir(r"\GPU Adapter Memory(*)\Dedicated Usage"),
        ) {
            (Some(motores), Some(memoria), Some(compartida), Some(tarjetas)) => {
                // SAFETY: consulta abierta. La primera muestra solo sirve de punto de partida del ritmo.
                unsafe { PdhCollectQueryData(consulta) };
                Some(Contadores { consulta, motores, memoria, compartida, tarjetas })
            }
            _ => {
                // SAFETY: se cierra la consulta que se acaba de abrir.
                unsafe { PdhCloseQuery(consulta) };
                None
            }
        }
    }

    /// Lo que usa cada proceso desde la medida anterior, por PID. Los que no usan la gráfica no salen.
    pub fn medir(&mut self) -> HashMap<u32, UsoGpu> {
        // SAFETY: consulta abierta.
        unsafe { PdhCollectQueryData(self.consulta) };
        // Solo la tarjeta con más memoria en uso: la integrada del procesador también sale.
        let Some((tarjeta, _)) = valores(self.tarjetas).into_iter().max_by(|a, b| a.1.total_cmp(&b.1)) else { return HashMap::new() };
        let de_esta = |nombre: &str| nombre.contains(&tarjeta).then(|| pid_de(nombre)).flatten();
        let mut por_tipo: HashMap<(u32, String), f64> = HashMap::new();
        for (nombre, v) in valores(self.motores) {
            if let Some(pid) = de_esta(&nombre) {
                let tipo = nombre.rsplit_once("engtype_").map_or("", |(_, t)| t).to_string();
                *por_tipo.entry((pid, tipo)).or_default() += v;
            }
        }
        let mut out: HashMap<u32, UsoGpu> = HashMap::new();
        for ((pid, tipo), v) in por_tipo {
            let (e, v) = (out.entry(pid).or_default(), v as f32);
            e.uso = e.uso.max(v);
            match tipo.as_str() {
                "3D" => e.tres_d = v,
                t if t.starts_with("VideoDecode") => e.video += v,
                _ => {}
            }
        }
        for (nombre, v) in valores(self.memoria) {
            if let Some(pid) = de_esta(&nombre) {
                out.entry(pid).or_default().vram_mb += (v / 1_048_576.0) as u64;
            }
        }
        for (nombre, v) in valores(self.compartida) {
            if let Some(pid) = de_esta(&nombre) {
                out.entry(pid).or_default().compartida_mb += (v / 1_048_576.0) as u64;
            }
        }
        out.retain(|_, u| u.uso >= 0.05 || u.vram_mb > 0 || u.compartida_mb > 0);
        out
    }
}

impl Drop for Contadores {
    fn drop(&mut self) {
        // SAFETY: la consulta es nuestra y no se vuelve a usar.
        unsafe { PdhCloseQuery(self.consulta) };
    }
}

/// Lo que dice la gráfica de sí misma.
#[derive(Debug, Clone, Default, serde::Serialize)]
pub struct Sensores {
    pub nombre: String,
    /// VRAM en MB.
    pub usada: u64,
    pub total: u64,
    /// El del último instante: salta mucho con lo que va a ráfagas.
    pub uso: u32,
    /// La media de los últimos segundos: lo que se enseña como cifra.
    pub uso_suave: u32,
    pub temp: u32,
    pub w: f64,
    pub w_max: f64,
    pub ventilador: u32,
    pub reloj: u32,
}

/// `None` sin una gráfica de NVIDIA. La biblioteca se abre una vez; si falla, se prueba de nuevo a la siguiente.
pub fn sensores() -> Option<Sensores> {
    use nvml_wrapper::{Nvml, enum_wrappers::device::{Clock, Sampling, TemperatureSensor}, enums::device::SampleValue};
    static NVML: std::sync::Mutex<Option<Nvml>> = std::sync::Mutex::new(None);
    let mut n = NVML.lock().unwrap();
    if n.is_none() {
        *n = Nvml::init().ok();
    }
    let leer = |n: &Nvml| -> Result<Sensores, nvml_wrapper::error::NvmlError> {
        let d = n.device_by_index(0)?;
        let m = d.memory_info()?;
        let uso = d.utilization_rates().map_or(0, |u| u.gpu);
        // La tarjeta guarda varias medidas por segundo: su media dice más que mirar una cada poco.
        let muestras: Vec<(u64, f64)> = d
            .samples(Sampling::GpuUtilization, None)
            .unwrap_or_default()
            .into_iter()
            .map(|s| {
                let v = match s.value {
                    SampleValue::F64(v) => v,
                    SampleValue::U32(v) => f64::from(v),
                    SampleValue::U64(v) => v as f64,
                    SampleValue::I64(v) => v as f64,
                };
                (s.timestamp, v)
            })
            .collect();
        Ok(Sensores {
            nombre: d.name()?,
            usada: m.used / 1_048_576,
            total: m.total / 1_048_576,
            uso,
            uso_suave: media_reciente(&muestras).unwrap_or(uso),
            temp: d.temperature(TemperatureSensor::Gpu).unwrap_or(0),
            w: f64::from(d.power_usage().unwrap_or(0)) / 1000.0,
            w_max: f64::from(d.enforced_power_limit().unwrap_or(0)) / 1000.0,
            ventilador: d.fan_speed(0).unwrap_or(0),
            reloj: d.clock_info(Clock::Graphics).unwrap_or(0),
        })
    };
    let r = n.as_ref().map(leer)?;
    if r.is_err() {
        *n = None; // el controlador se ha actualizado o reiniciado
    }
    r.ok()
}

/// La media de las medidas de los últimos 6 segundos (la hora de cada una va en microsegundos).
fn media_reciente(muestras: &[(u64, f64)]) -> Option<u32> {
    let desde = muestras.iter().map(|m| m.0).max()?.saturating_sub(6_000_000);
    let l: Vec<f64> = muestras.iter().filter(|m| m.0 > desde).map(|m| m.1).collect();
    Some((l.iter().sum::<f64>() / l.len() as f64).round().clamp(0.0, 100.0) as u32)
}

/// Los valores de un contador con comodín: nombre de cada instancia y su valor.
fn valores(contador: PDH_HCOUNTER) -> Vec<(String, f64)> {
    let formato = PDH_FMT_DOUBLE | PDH_FMT_NOCAP100;
    // Entre pedir el tamaño y leer pueden aparecer instancias nuevas: se reintenta.
    for _ in 0..3 {
        let (mut bytes, mut n) = (0u32, 0u32);
        // SAFETY: sin búfer, solo pregunta el tamaño.
        let r = unsafe { PdhGetFormattedCounterArrayW(contador, formato, &mut bytes, &mut n, null_mut()) };
        if r != PDH_MORE_DATA {
            return Vec::new();
        }
        // Alineado a 8 bytes, como piden los elementos (llevan un f64).
        let mut buf = vec![0u64; (bytes as usize).div_ceil(8).max(1)];
        // SAFETY: búfer del tamaño pedido; PDH escribe los elementos al principio y los nombres detrás.
        let r = unsafe { PdhGetFormattedCounterArrayW(contador, formato, &mut bytes, &mut n, buf.as_mut_ptr().cast()) };
        if r == PDH_MORE_DATA {
            continue;
        }
        if r != 0 {
            return Vec::new();
        }
        // SAFETY: PDH ha dejado `n` elementos al principio del búfer, y sus nombres apuntan dentro del mismo búfer.
        let elementos = unsafe { std::slice::from_raw_parts(buf.as_ptr().cast::<PDH_FMT_COUNTERVALUE_ITEM_W>(), n as usize) };
        return elementos
            .iter()
            .filter(|e| matches!(e.FmtValue.CStatus, PDH_CSTATUS_VALID_DATA | PDH_CSTATUS_NEW_DATA))
            // SAFETY: con PDH_FMT_DOUBLE, el valor está en `doubleValue`; el nombre es un texto terminado en cero.
            .map(|e| (unsafe { texto(e.szName) }, unsafe { e.FmtValue.Anonymous.doubleValue }))
            .collect();
    }
    Vec::new()
}

/// SAFETY: `p` es nulo o apunta a un texto UTF-16 terminado en cero.
unsafe fn texto(p: *const u16) -> String {
    if p.is_null() {
        return String::new();
    }
    let mut n = 0;
    // SAFETY: se lee hasta el cero final.
    while unsafe { *p.add(n) } != 0 {
        n += 1;
    }
    // SAFETY: los `n` caracteres anteriores al cero.
    String::from_utf16_lossy(unsafe { std::slice::from_raw_parts(p, n) })
}

/// Las instancias se llaman `pid_1234_luid_..._engtype_3D` (motores) o `pid_1234_luid_..._phys_0` (memoria).
fn pid_de(instancia: &str) -> Option<u32> {
    let resto = instancia.strip_prefix("pid_")?;
    resto[..resto.find('_').unwrap_or(resto.len())].parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saca_el_pid_de_la_instancia() {
        assert_eq!(pid_de("pid_12840_luid_0x00000000_0x0000D1B6_phys_0_eng_0_engtype_3D"), Some(12840));
        assert_eq!(pid_de("pid_4_luid_0x0_phys_0"), Some(4));
        assert_eq!(pid_de("_Total"), None);
    }

    #[test]
    fn la_media_de_lo_reciente() {
        assert_eq!(media_reciente(&[(1_000_000, 100.0), (9_000_000, 90.0), (10_000_000, 10.0), (11_000_000, 50.0)]), Some(50));
        assert_eq!(media_reciente(&[]), None);
    }

    #[test]
    fn mide_sin_romperse() {
        // En un PC sin gráfica no hay contadores: entonces no hay nada que medir, y está bien.
        if let Some(mut c) = Contadores::abrir() {
            let m = c.medir();
            assert!(m.values().all(|u| u.uso >= 0.0));
        }
    }
}
