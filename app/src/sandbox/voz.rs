//! Las pruebas de voz, en los dos sentidos: hablar (se juzga de oído) y oír (se puntúa sola, por las palabras falladas). Y las de
//! música, que van igual que las de hablar: un estilo y una letra, y sale una canción.
//!
//! Se habla directamente con cada motor. Para cada prueba se lanza uno propio, en un puerto libre: el que usan los demás
//! programas no se toca, y en frío es en frío. Sirven los motores de voz de K-Lab (`[voz]` en su manifiesto) los que se
//! estén probando, que solo necesitan un `Sandbox\Candidatos\<nombre>\motor.toml`, y los programas de música, conectados en
//! `conectores\` del repo. Todos hablan igual (`voz/comun.py`):
//! `/estado`, `/v1/audio/load` y `/v1/audio/speech` o `/v1/audio/transcriptions`. Los modelos de decidir se lanzan igual
//! (`hace = "decidir"`), y responden a `/v1/decide` (`decidir.rs`).

use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Instant;

use anyhow::{Context, Result, bail, ensure};
use klab_core::manifiesto::{HaceVoz, Orden, Voces};
use serde::Deserialize;
use serde_json::{Value, json};

use super::{Carpetas, Donde, HUECO, Modelo, Prueba, Respuesta, Tipo, huella_de, limpio, pasar::agente, valido};
use crate::App;

/// Donde va el puerto en los argumentos de un candidato, y dónde tiene que ir el modelo (`grafica` o `cpu`).
const PUERTO: &str = "{puerto}";
const DONDE: &str = "{donde}";
/// La VRAM que se pide en el turno para el que no dice la suya.
const MIB: u32 = 3000;

// ---------- Los motores que hay ----------

/// Un motor que se está probando: `motor.toml`.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Candidato {
    nombre: String,
    hace: HaceVoz,
    #[serde(default)]
    voces: Voces,
    #[serde(default)]
    idiomas: Vec<String>,
    #[serde(default)]
    clona: bool,
    #[serde(default)]
    pide_idioma: bool,
    /// Dónde puede ir, y lo primero, donde va si no se dice. Sin ponerlo, en la CPU.
    #[serde(default)]
    va_en: Vec<Donde>,
    /// Lo que ocupa en ella.
    #[serde(default)]
    mib: Option<u32>,
    /// Sus archivos, para medirlo en frío, y los repos (`autor/modelo`) que ha dejado en la caché de Hugging Face.
    #[serde(default)]
    modelos: Vec<String>,
    consola: Orden,
}

/// Un motor de voz que el Sandbox puede lanzar.
pub struct Motor {
    id: String,
    nombre: String,
    hace: HaceVoz,
    voces: Voces,
    idiomas: Vec<String>,
    clona: bool,
    pide_idioma: bool,
    va_en: Vec<Donde>,
    pub mib: u32,
    carpeta: PathBuf,
    consola: Orden,
    modelos: Vec<PathBuf>,
    repos: Vec<String>,
}

fn de_klab(app: &App) -> Vec<Motor> {
    app.manifiestos()
        .into_iter()
        .filter_map(|p| {
            let v = p.voz.clone()?;
            let mut consola = p.arrancar.iter().find_map(|a| a.consola.clone())?;
            let suyo = v.motor.to_string();
            consola.argumentos.iter_mut().filter(|a| **a == suyo).for_each(|a| *a = PUERTO.into());
            let carpeta = p.carpeta(&app.raiz);
            Some(Motor { va_en: vec![if v.recurso.is_some() { Donde::Grafica } else { Donde::Cpu }], mib: v.mib.unwrap_or(MIB), modelos: p.modelos.iter().filter(|m| !m.contains('/')).map(|m| carpeta.join(app.raiz.expandir(m))).collect(), repos: Vec::new(), id: p.id, nombre: p.nombre, hace: v.hace, voces: v.voces, idiomas: v.idiomas, clona: v.clona, pide_idioma: v.pide_idioma, carpeta, consola })
        })
        .collect()
}

/// Los de `conectores`, en el repo, y los de `Candidatos`. El que está mal escrito se devuelve con el motivo, para que se vea.
fn conectados(app: &App) -> Vec<Result<Motor, (String, String)>> {
    let mut v = en(app, &app.raiz.repo.join("conectores"));
    v.extend(en(app, &Carpetas::de(app).candidatos));
    v
}

fn en(app: &App, dir: &Path) -> Vec<Result<Motor, (String, String)>> {
    std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let (carpeta, nombre) = (e.path(), e.file_name().to_string_lossy().into_owned());
            let t = std::fs::read_to_string(carpeta.join("motor.toml")).ok()?;
            Some(leer(&t, &nombre, carpeta, &|s| app.raiz.expandir(s)).map_err(|e| (nombre, format!("su motor.toml no vale: {}", e.to_string().lines().next().unwrap_or_default()))))
        })
        .collect()
}

fn leer(t: &str, id: &str, carpeta: PathBuf, expandir: &dyn Fn(&str) -> String) -> Result<Motor> {
    let c: Candidato = toml::from_str(t).map_err(|e| anyhow::anyhow!("{}", e.message()))?;
    ensure!(c.consola.argumentos.iter().any(|a| a.contains(PUERTO)), "a sus argumentos les falta {PUERTO}");
    ensure!(c.va_en.len() < 2 || c.consola.argumentos.iter().any(|a| a.contains(DONDE)), "puede ir en dos sitios y a sus argumentos les falta {DONDE}");
    let (repos, modelos): (Vec<String>, Vec<String>) = c.modelos.into_iter().partition(|m| m.contains('/') && !m.contains('\\'));
    let modelos = modelos.iter().map(|m| carpeta.join(expandir(m))).collect();
    let consola = Orden { ejecutar: expandir(&c.consola.ejecutar), ..c.consola };
    Ok(Motor { id: limpio(id), nombre: c.nombre, hace: c.hace, voces: c.voces, idiomas: c.idiomas, clona: c.clona, pide_idioma: c.pide_idioma, va_en: if c.va_en.is_empty() { vec![Donde::Cpu] } else { c.va_en }, mib: c.mib.unwrap_or(MIB), carpeta, consola, modelos, repos })
}

/// Los candidatos que usan un modelo de la lista de K-Lab.
pub fn candidatos_con(app: &App) -> impl Fn(&klab_core::modelos::Modelo) -> Vec<String> + use<> {
    let l: Vec<Motor> = en(app, &Carpetas::de(app).candidatos).into_iter().flatten().collect();
    move |m| {
        let repo = format!("{}/{}", m.carpeta, m.nombre);
        l.iter().filter(|c| c.repos.iter().any(|r| r.eq_ignore_ascii_case(&repo)) || c.modelos.iter().any(|d| Path::new(&m.ruta).starts_with(d))).map(|c| c.nombre.clone()).collect()
    }
}

fn le_toca(tipo: Tipo, hace: HaceVoz) -> bool {
    matches!((tipo, hace), (Tipo::Hablar, HaceVoz::Hablar) | (Tipo::Oir, HaceVoz::Oir) | (Tipo::Musica, HaceVoz::Componer) | (Tipo::Decidir, HaceVoz::Decidir))
}

/// Los motores que hay para una prueba, cada uno con las voces que puede usar en ella. Los que no valen, con el motivo.
pub fn modelos(app: &App, tipo: Tipo, idioma: Option<&str>, clonar: bool) -> Vec<Modelo> {
    let mut v = Vec::new();
    for m in de_klab(app).into_iter().map(Ok).chain(conectados(app)) {
        match m {
            Ok(m) if le_toca(tipo, m.hace) => v.push(m.como_modelo(idioma, clonar)),
            Ok(_) => {}
            Err((nombre, motivo)) => v.push(Modelo { clave: format!("voz:{}", limpio(&nombre)), nombre, variante: None, bytes: None, motivo: Some(motivo), donde: None, va_en: Vec::new(), voces: Vec::new(), pide_idioma: false }),
        }
    }
    v
}

impl Motor {
    /// El de una clave (`voz:<motor>` o `voz:<motor>:<voz>`), y la voz.
    pub fn de(app: &App, clave: &str) -> Result<(Self, Option<String>)> {
        let c = clave.strip_prefix("voz:").context("no es un motor de voz")?;
        let (id, voz) = c.split_once(':').map_or((c, None), |(i, v)| (i, Some(v.to_string())));
        let m = de_klab(app).into_iter().chain(conectados(app).into_iter().flatten()).find(|m| m.id == id).with_context(|| format!("ya no está el motor {id}"))?;
        Ok((m, voz))
    }

    fn como_modelo(&self, idioma: Option<&str>, clonar: bool) -> Modelo {
        let voces = if clonar { Vec::new() } else { self.voces.de(idioma) };
        let exe = self.carpeta.join(&self.consola.ejecutar);
        let hace = if matches!(self.hace, HaceVoz::Oir | HaceVoz::Decidir) { "entiende" } else { "habla" };
        let motivo = if !exe.is_file() {
            Some(format!("falta {}", exe.display()))
        } else if let Some(i) = idioma.filter(|i| !self.idiomas.is_empty() && !self.idiomas.iter().any(|x| x == i)) {
            Some(if let [solo] = &self.idiomas[..] { format!("solo {hace} {}", nombre_de(solo)) } else { format!("no {hace} {}", nombre_de(i)) })
        } else if idioma.is_none() && self.pide_idioma {
            Some("no reconoce el idioma: hay que decirlo en la prueba".into())
        } else if clonar && !self.clona {
            Some("no clona voces".into())
        } else if !clonar && voces.is_empty() && self.voces != Voces::default() {
            Some("no tiene voces en ese idioma".into())
        } else {
            None
        };
        Modelo { clave: format!("voz:{}", self.id), nombre: self.nombre.clone(), variante: None, bytes: None, motivo, donde: if let [uno] = self.va_en[..] { Some(uno) } else { None }, va_en: self.va_en.clone(), voces, pide_idioma: self.pide_idioma }
    }

    /// Si puede transcribir un audio suelto, fuera de una prueba: sin turno de la gráfica, solo los que van en la CPU.
    pub fn transcribe_suelto(&self) -> bool {
        self.hace == HaceVoz::Oir && self.va_en.contains(&Donde::Cpu)
    }

    /// La orden que lo lanza en ese puerto. `en_frio`: con sus archivos fuera de la caché de Windows, para medirlo.
    pub fn orden(&self, app: &App, puerto: u16, donde: Donde, en_frio: bool) -> Result<Command> {
        let exe = self.carpeta.join(&self.consola.ejecutar);
        ensure!(exe.is_file(), "falta {}", exe.display());
        if en_frio {
            self.modelos.iter().for_each(|m| enfriar(m, 4));
        }
        let mut c = Command::new(exe);
        c.args(self.consola.argumentos.iter().map(|a| app.raiz.expandir(&a.replace(PUERTO, &puerto.to_string()).replace(DONDE, if donde == Donde::Cpu { "cpu" } else { "grafica" }))));
        c.current_dir(self.consola.carpeta.as_ref().map_or(self.carpeta.clone(), |d| self.carpeta.join(app.raiz.expandir(d))));
        crate::acciones::sin_python_ajeno(&mut c);
        c.env("PYTHONUNBUFFERED", "1").env("PYTHONUTF8", "1");
        c.envs(self.consola.entorno.iter().map(|(k, v)| (k, app.raiz.expandir(v))));
        Ok(c)
    }
}

/// Un motor con una de sus voces, que es lo que se compara.
pub fn con_voz(m: &Modelo, voz: &str) -> Modelo {
    Modelo { clave: format!("{}:{voz}", m.clave), nombre: format!("{} · {}", m.nombre, con_mayuscula(voz)), voces: Vec::new(), ..m.clone() }
}

/// El modelo que pide una clave (`voz:<motor>` o `voz:<motor>:<voz>`) entre los que hay para la prueba.
pub fn elegido(hay: &[Modelo], clave: &str) -> Option<Modelo> {
    if let Some(m) = hay.iter().find(|m| m.clave == clave) {
        return Some(m.voces.first().map_or_else(|| m.clone(), |v| con_voz(m, v)));
    }
    let (motor, voz) = clave.rsplit_once(':')?;
    let m = hay.iter().find(|m| m.clave == motor)?;
    m.voces.iter().any(|v| v == voz).then(|| con_voz(m, voz))
}

fn nombre_de(idioma: &str) -> &str {
    const NOMBRES: [(&str, &str); 10] = [("es", "español"), ("en", "inglés"), ("fr", "francés"), ("de", "alemán"), ("it", "italiano"), ("pt", "portugués"), ("ru", "ruso"), ("ja", "japonés"), ("ko", "coreano"), ("zh", "chino")];
    NOMBRES.iter().find(|(i, _)| *i == idioma).map_or(idioma, |(_, n)| n)
}

fn enfriar(p: &Path, hondo: u8) {
    if p.is_file() {
        super::pasar::enfriar(p);
    } else if hondo > 0 {
        std::fs::read_dir(p).into_iter().flatten().flatten().for_each(|e| enfriar(&e.path(), hondo - 1));
    }
}

fn con_mayuscula(s: &str) -> String {
    let mut c = s.chars();
    c.next().map_or(String::new(), |p| p.to_uppercase().chain(c).collect())
}

// ---------- Pasar la prueba ----------

pub struct Hecho {
    pub frio_s: f64,
    pub caliente_s: f64,
    /// Segundos de audio por segundo de trabajo.
    pub tps: f64,
    pub respuestas: Vec<Respuesta>,
}

/// La voz que hay que clonar, como se le dice a un motor: su archivo, que está en este PC, y lo que dice.
fn muestra(app: &App, p: &Prueba) -> Result<Value> {
    let Some(m) = &p.muestra else { return Ok(json!({})) };
    Ok(json!({ "muestra": Carpetas::de(app).audio(&m.audio)?, "muestra_texto": m.texto }))
}

/// Lo deja con el modelo cargado. La voz que haya que clonar se le da ya: algunos la preparan antes de cargar lo demás.
pub fn cargar(app: &App, base: &str, p: &Prueba) -> Result<()> {
    let r = agente().post(format!("{base}/v1/audio/load")).send_json(muestra(app, p)?).context("no responde")?;
    leida(r).map(|_| ()).context("no ha cargado su modelo")
}

/// `inicio`: cuando el motor ha empezado a arrancar. `carpeta`: donde van los audios.
pub fn pasar(app: &App, base: &str, voz: Option<&str>, p: &Prueba, inicio: Instant, carpeta: &Path, sigue: &dyn Fn() -> bool, hechos: &dyn Fn(usize)) -> Result<Hecho> {
    let uno = |n: usize| -> Respuesta {
        let mut r = Respuesta::default();
        let x = if p.tipo == Tipo::Oir { oir(app, base, p, n, &mut r) } else { hablar(app, base, voz, p, n, carpeta, &mut r) };
        if let Err(e) = x {
            r.error = Some(format!("{e:#}"));
        }
        r
    };
    let mut respuestas = Vec::new();
    let (mut frio_s, mut caliente_s) = (0.0, 0.0);
    for n in 0..p.textos.len() {
        let mut r = uno(n);
        ensure!(sigue(), "parado");
        if p.tipo == Tipo::Musica {
            // Una canción tarda demasiado para repetir la primera: ya cargado, la media de todas.
            if n == 0 {
                frio_s = inicio.elapsed().as_secs_f64();
            }
            caliente_s += r.total_s / p.textos.len() as f64;
        } else if n == 0 {
            frio_s = inicio.elapsed().as_secs_f64();
            // El mismo, ya cargado: el tiempo que vale es este.
            if r.error.is_none() {
                r = uno(n);
                caliente_s = r.total_s;
            }
        }
        ensure!(sigue(), "parado");
        respuestas.push(r);
        hechos(n + 1);
    }
    if respuestas.iter().all(|r| r.error.is_some()) {
        bail!("ha fallado en todos: {}", respuestas[0].error.as_deref().unwrap_or_default());
    }
    let (audio, trabajo) = respuestas.iter().filter(|r| r.error.is_none()).fold((0.0, 0.0), |(a, t), r| (a + r.audio_s.unwrap_or(0.0), t + r.total_s));
    Ok(Hecho { frio_s, caliente_s, tps: if trabajo > 0.0 { audio / trabajo } else { 0.0 }, respuestas })
}

fn hablar(app: &App, base: &str, voz: Option<&str>, p: &Prueba, n: usize, carpeta: &Path, r: &mut Respuesta) -> Result<()> {
    let mut cuerpo = muestra(app, p)?;
    cuerpo["input"] = json!(p.textos[n].texto);
    cuerpo["response_format"] = json!("wav");
    cuerpo["seed"] = json!(p.ajustes.semilla);
    let musica = p.tipo == Tipo::Musica;
    if musica {
        cuerpo["input"] = json!(p.prompt.replace(HUECO, &p.textos[n].texto));
        cuerpo["lyrics"] = json!(p.textos[n].letra);
        cuerpo["duration"] = json!(p.segundos);
    }
    if let Some(v) = voz {
        cuerpo["voice"] = json!(v);
    }
    if let Some(i) = &p.idioma {
        cuerpo["lang"] = json!(i);
    }
    let desde = Instant::now();
    let b = leida(agente().post(format!("{base}/v1/audio/{}", if musica { "music" } else { "speech" })).send_json(cuerpo).context("no responde")?)?;
    r.total_s = desde.elapsed().as_secs_f64();
    let w = Wav::leer(&b).context("lo que ha devuelto no es un WAV")?;
    ensure!(w.segundos > 0.05 && (!musica || w.nivel > -90.0), "no se oye nada");
    (r.audio_s, r.nivel) = (Some(w.segundos), Some(w.nivel));
    let nombre = format!("{}-{}", n + 1, huella_de(&b, 6));
    std::fs::create_dir_all(carpeta)?;
    let wav = carpeta.join(format!("{nombre}.wav"));
    std::fs::write(&wav, &b)?;
    // Una canción en WAV son 35 MB: en FLAC suena igual y ocupa la mitad.
    let flac = musica && a_flac(&wav);
    r.archivo = Some(format!("{nombre}.{}", if flac { "flac" } else { "wav" }));
    Ok(())
}

/// Pasa un WAV a FLAC, al lado, y lo quita. Si no hay ffmpeg, se queda como está.
fn a_flac(wav: &Path) -> bool {
    use std::os::windows::process::CommandExt;
    let flac = wav.with_extension("flac");
    let bien = Command::new("ffmpeg").args(["-v", "error", "-y", "-i"]).arg(wav).arg(&flac).creation_flags(0x0800_0000).status().is_ok_and(|s| s.success());
    let _ = std::fs::remove_file(if bien { wav } else { &flac });
    bien
}

fn oir(app: &App, base: &str, p: &Prueba, n: usize, r: &mut Respuesta) -> Result<()> {
    let audio = std::fs::read(Carpetas::de(app).audio(p.textos[n].audio.as_deref().context("falta el audio")?)?)?;
    r.audio_s = Wav::leer(&audio).map(|w| w.segundos);
    // Vacío también vale: es que no ha oído nada, y cuenta como todo fallado.
    (r.texto, r.total_s) = transcribir(base, &audio, p.idioma.as_deref())?;
    Ok(())
}

/// Lo que dice un audio, y lo que ha tardado en escribirlo.
pub fn transcribir(base: &str, audio: &[u8], idioma: Option<&str>) -> Result<(String, f64)> {
    let mut campos = vec![("response_format", "json")];
    campos.extend(idioma.map(|i| ("language", i)));
    let (tipo, cuerpo) = formulario(&campos, audio);
    let desde = Instant::now();
    let b = leida(agente().post(format!("{base}/v1/audio/transcriptions")).header("content-type", tipo).send(&cuerpo[..]).context("no responde")?)?;
    let s = desde.elapsed().as_secs_f64();
    let v: Value = serde_json::from_slice(&b).context("la respuesta no se entiende")?;
    Ok((v["text"].as_str().context("la respuesta no trae el texto")?.trim().to_string(), s))
}

/// El cuerpo de una respuesta buena; de una mala, lo que dice que ha pasado.
fn leida(mut r: ureq::http::Response<ureq::Body>) -> Result<Vec<u8>> {
    let (bien, codigo) = (r.status().is_success(), r.status());
    let b = r.body_mut().with_config().limit(200 << 20).read_to_vec().context("se ha cortado la respuesta")?;
    if !bien {
        let v: Value = serde_json::from_slice(&b).unwrap_or_default();
        bail!("{}", v["error"]["message"].as_str().map_or_else(|| format!("ha dado un error ({codigo})"), |m| m.chars().take(300).collect()));
    }
    Ok(b)
}

/// Un formulario con un audio: su tipo y su cuerpo.
fn formulario(campos: &[(&str, &str)], audio: &[u8]) -> (String, Vec<u8>) {
    let raya = format!("klab-{}", huella_de(audio, 12));
    let mut b = Vec::with_capacity(audio.len() + 512);
    for (k, v) in campos {
        b.extend(format!("--{raya}\r\nContent-Disposition: form-data; name=\"{k}\"\r\n\r\n{v}\r\n").bytes());
    }
    b.extend(format!("--{raya}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"audio.wav\"\r\nContent-Type: audio/wav\r\n\r\n").bytes());
    b.extend(audio);
    b.extend(format!("\r\n--{raya}--\r\n").bytes());
    (format!("multipart/form-data; boundary={raya}"), b)
}

// ---------- El audio ----------

/// Lo que se mira de un WAV.
#[derive(Debug)]
pub struct Wav {
    pub canales: u16,
    pub hz: u32,
    pub bits: u16,
    pub segundos: f64,
    /// Cómo de fuerte suena, en decibelios (0 es el tope), sin contar los silencios. Para oírlos todos igual de fuerte.
    pub nivel: f64,
}

impl Wav {
    pub fn leer(b: &[u8]) -> Option<Self> {
        let (n16, n32) = (|i: usize| Some(u16::from_le_bytes(b.get(i..i + 2)?.try_into().ok()?)), |i: usize| Some(u32::from_le_bytes(b.get(i..i + 4)?.try_into().ok()?)));
        if !b.starts_with(b"RIFF") || b.get(8..12)? != b"WAVE" {
            return None;
        }
        let (mut i, mut forma) = (12, None);
        loop {
            let (id, largo, dentro) = (b.get(i..i + 4)?, n32(i + 4)? as usize, i + 8);
            if id == b"fmt " {
                // El tipo, los canales, las muestras por segundo y los bits; en el extendido, el tipo va más adelante.
                let tipo = match n16(dentro)? {
                    0xFFFE => n16(dentro + 24)?,
                    t => t,
                };
                forma = Some((tipo, n16(dentro + 2)?, n32(dentro + 4)?, n16(dentro + 14)?));
            } else if id == b"data" {
                let (tipo, canales, hz, bits) = forma?;
                // El que sale según se genera no sabe lo que mide: hasta el final.
                let datos = &b[dentro..dentro.saturating_add(largo).min(b.len())];
                let muestras: Vec<f64> = match (tipo, bits) {
                    (1, 16) => datos.chunks_exact(2).map(|x| f64::from(i16::from_le_bytes([x[0], x[1]])) / 32768.0).collect(),
                    (3, 32) => datos.chunks_exact(4).map(|x| f64::from(f32::from_le_bytes([x[0], x[1], x[2], x[3]]))).collect(),
                    _ => return None,
                };
                let por_segundo = f64::from(hz) * f64::from(canales);
                if por_segundo <= 0.0 {
                    return None;
                }
                return Some(Wav { canales, hz, bits, segundos: muestras.len() as f64 / por_segundo, nivel: nivel(&muestras, (por_segundo * 0.05) as usize) });
            }
            i = dentro.checked_add(largo)?.checked_add(largo % 2)?;
        }
    }
}

/// La media de los trozos en que hay voz: los que quedan a menos de 30 dB del más fuerte.
fn nivel(muestras: &[f64], trozo: usize) -> f64 {
    let t: Vec<f64> = muestras.chunks(trozo.max(1)).map(|c| c.iter().map(|x| x * x).sum::<f64>() / c.len() as f64).collect();
    let tope = t.iter().copied().fold(0.0, f64::max);
    let voz: Vec<f64> = t.into_iter().filter(|x| *x > tope / 1000.0).collect();
    if voz.is_empty() {
        return -100.0;
    }
    (100.0 * (voz.iter().sum::<f64>() / voz.len() as f64).log10()).round() / 10.0
}

/// Que un audio sea como los deja la interfaz: un canal, 16 bits y 16 kHz; la muestra de una voz, 44,1 kHz, para no perderla.
pub fn comprobar_audio(b: &[u8], muestra: bool) -> Result<()> {
    let w = Wav::leer(b).context("no es un audio WAV")?;
    ensure!((w.hz, w.canales, w.bits) == (if muestra { 44_100 } else { 16_000 }, 1, 16), "el audio no está como tiene que estar");
    if muestra {
        ensure!((3.0..=30.5).contains(&w.segundos), "la muestra de una voz tiene que durar entre 3 y 30 segundos");
    } else {
        ensure!((0.2..=300.0).contains(&w.segundos), "el audio tiene que durar entre 0,2 segundos y 5 minutos");
    }
    ensure!(w.nivel > -90.0, "en el audio no se oye nada");
    Ok(())
}

pub fn nombre_valido(n: &str) -> bool {
    n.strip_suffix(".wav").is_some_and(valido)
}

#[cfg(test)]
pub mod tests {
    use super::*;

    /// Un WAV de un tono, con medio segundo de silencio delante.
    pub fn wav(hz: u32, segundos: f64, fuerza: f64) -> Vec<u8> {
        let n = (f64::from(hz) * segundos) as usize;
        let d: Vec<u8> = (0..n).flat_map(|i| ((if i < n / 2 { 0.0 } else { (i as f64 * 0.3).sin() * fuerza } * 32767.0) as i16).to_le_bytes()).collect();
        [b"RIFF", &(d.len() as u32 + 36).to_le_bytes()[..], b"WAVEfmt ", &16u32.to_le_bytes(), &1u16.to_le_bytes(), &1u16.to_le_bytes(), &hz.to_le_bytes(), &(hz * 2).to_le_bytes(), &2u16.to_le_bytes(), &16u16.to_le_bytes(), b"data", &(d.len() as u32).to_le_bytes(), &d].concat()
    }

    #[test]
    fn mide_un_wav() {
        let w = Wav::leer(&wav(16_000, 1.0, 0.5)).unwrap();
        // El silencio no cuenta: un tono de 0,5 son -9 dB.
        assert!((w.segundos - 1.0).abs() < 1e-9 && (w.nivel + 9.0).abs() < 0.3, "{w:?}");
        let mut sin_medida = wav(24_000, 2.0, 0.1);
        sin_medida[40..44].copy_from_slice(&u32::MAX.to_le_bytes());
        assert!((Wav::leer(&sin_medida).unwrap().segundos - 2.0).abs() < 1e-9);
        assert!(Wav::leer(b"RIFF0000WAVEfmt ").is_none() && Wav::leer(b"ID3").is_none() && Wav::leer(b"").is_none());
    }

    #[test]
    fn que_audios_valen() {
        comprobar_audio(&wav(16_000, 1.0, 0.5), false).unwrap();
        comprobar_audio(&wav(44_100, 5.0, 0.5), true).unwrap();
        assert!(comprobar_audio(&wav(44_100, 1.0, 0.5), true).is_err() && comprobar_audio(&wav(16_000, 5.0, 0.5), true).is_err());
        for malo in [wav(44_100, 1.0, 0.5), wav(16_000, 0.1, 0.5), wav(16_000, 1.0, 0.0), b"OggS".to_vec()] {
            assert!(comprobar_audio(&malo, false).is_err());
        }
    }

    #[test]
    fn lee_un_candidato() {
        let t = "nombre = \"Otro\"\nhace = \"hablar\"\nidiomas = [\"es\", \"en\"]\nva_en = [\"grafica\"]\nmodelos = [\"autor/repo\", \"x.gguf\"]\n[voces]\nes = [\"ana\", \"luis\"]\nen = [\"tom\"]\n[consola]\nejecutar = \"x.exe\"\nargumentos = [\"--port\", \"{puerto}\"]";
        let dir = tempfile::tempdir().unwrap();
        let m = leer(t, "Otro Motor", dir.path().into(), &str::to_string).unwrap();
        assert_eq!((m.repos.len(), m.modelos.clone()), (1, vec![dir.path().join("x.gguf")]));
        assert!(m.como_modelo(None, false).motivo.unwrap().starts_with("falta"));
        std::fs::write(dir.path().join("x.exe"), "").unwrap();
        let por_que = |i, c| m.como_modelo(i, c).motivo;
        assert_eq!((por_que(Some("es"), false), por_que(Some("fr"), false), por_que(Some("es"), true)), (None, Some("no habla francés".into()), Some("no clona voces".into())));
        let (es, todas) = (m.como_modelo(Some("es"), false), m.como_modelo(None, false));
        assert_eq!((es.clave.as_str(), es.voces.len(), todas.voces.len()), ("voz:otro-motor", 2, 3));
        let pide = |c| elegido(std::slice::from_ref(&es), c).map(|m| (m.clave, m.nombre, m.voces.len()));
        assert_eq!(pide("voz:otro-motor:luis"), Some(("voz:otro-motor:luis".into(), "Otro · Luis".into(), 0)));
        assert!(!m.transcribe_suelto() && !es.pide_idioma);
        let o = leer("nombre = \"O\"\nhace = \"oir\"\npide_idioma = true\n[consola]\nejecutar = \"x.exe\"\nargumentos = [\"{puerto}\"]", "o", dir.path().into(), &str::to_string).unwrap();
        assert!(o.transcribe_suelto() && o.como_modelo(None, false).motivo.is_some() && o.como_modelo(Some("es"), false).motivo.is_none());
        assert_eq!(es.donde, Some(Donde::Grafica));
        // El que puede ir en dos sitios tiene que saber en cuál.
        let dos = t.replace("[\"grafica\"]", "[\"cpu\", \"grafica\"]");
        assert!(leer(&dos, "x", "c".into(), &str::to_string).is_err());
        let dos = leer(&dos.replace("\"{puerto}\"", "\"{puerto}\", \"{donde}\""), "x", dir.path().into(), &str::to_string).unwrap().como_modelo(None, false);
        assert!(dos.donde.is_none() && dos.va_en == [Donde::Cpu, Donde::Grafica]);
        // Sin decir cuál, la primera; la de otro idioma, no.
        assert_eq!(pide("voz:otro-motor").unwrap().0, "voz:otro-motor:ana");
        assert!(pide("voz:otro-motor:tom").is_none() && pide("voz:nada").is_none());
        assert!(leer(&t.replace("{puerto}", "80"), "x", "c".into(), &str::to_string).is_err() && leer("nombre = 1", "x", "c".into(), &str::to_string).is_err());
    }

    #[test]
    fn el_formulario_lleva_el_audio() {
        let (tipo, b) = formulario(&[("language", "es")], b"\0\xff");
        let raya = tipo.split_once("boundary=").unwrap().1;
        assert!(b.starts_with(format!("--{raya}\r\n").as_bytes()) && b.ends_with(format!("\r\n--{raya}--\r\n").as_bytes()));
        assert!(b.windows(6).any(|x| x == b"\r\n\r\n\0\xff"));
    }
}
