//! El Sandbox: comparar modelos con las mismas pruebas. Una prueba es un prompt con `{texto}` y una lista de textos; se
//! guarda en `Sandbox\Pruebas` y vale para cualquier modelo. Cada vez que un modelo pasa una prueba queda un archivo en
//! `Sandbox\Resultados\<prueba>`, con lo que se le preguntó, lo que respondió y lo que tardó y ocupó: un modelo nuevo se
//! pasa solo y se compara con los de antes.
//!
//! Solo se comparan resultados con la misma huella (el mismo prompt, los mismos textos y los mismos ajustes): si la prueba
//! cambia, los de antes se siguen viendo, pero aparte.

mod comfy;
mod pasar;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use anyhow::{Context, Result, bail, ensure};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tauri::{AppHandle, Manager};

use crate::{App, act_modelos::escribir, novedades::ahora};

/// Donde va cada texto en el prompt.
const HUECO: &str = "{texto}";
/// Las que hay al estrenar el Sandbox.
const EJEMPLOS: &str = include_str!("sandbox/ejemplos.json");

#[derive(Clone, Serialize, Deserialize)]
pub struct Texto {
    texto: String,
    /// Una respuesta buena, para tenerla al lado al comparar. No se le enseña al modelo.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    referencia: String,
}

#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Ajustes {
    temperatura: f64,
    semilla: u32,
    /// Lo más que puede escribir en cada respuesta, en tokens.
    max_tokens: u32,
    /// Solo para los que carga el Sandbox: los de Llama-Swap llevan el suyo.
    contexto: u32,
    /// Dejar que piense antes de responder el que sepa.
    pensar: bool,
}

impl Default for Ajustes {
    fn default() -> Self {
        Ajustes { temperatura: 0.0, semilla: 1, max_tokens: 1024, contexto: 8192, pensar: false }
    }
}

/// Qué se compara: el tipo de modelo, qué responde y cómo se mide.
#[derive(Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Tipo {
    #[default]
    Texto,
    Imagen,
}

#[derive(Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Tamano {
    ancho: u32,
    alto: u32,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Prueba {
    #[serde(default)]
    id: String,
    #[serde(default)]
    tipo: Tipo,
    /// El tamaño, en las de imagen.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    imagen: Option<Tamano>,
    nombre: String,
    /// Para qué es, en la lista de pruebas.
    #[serde(default)]
    descripcion: String,
    prompt: String,
    #[serde(default)]
    sistema: String,
    #[serde(default)]
    ajustes: Ajustes,
    textos: Vec<Texto>,
}

impl Prueba {
    /// Lo que hace que dos resultados se puedan comparar. El nombre, la descripción y las referencias no cuentan.
    fn huella(&self) -> String {
        let t: Vec<&str> = self.textos.iter().map(|t| t.texto.as_str()).collect();
        // Las de texto, igual que antes de que hubiera tipos: sus resultados siguen valiendo.
        let v = match self.imagen {
            None => serde_json::to_vec(&(&self.prompt, &self.sistema, &self.ajustes, t)),
            Some(i) => serde_json::to_vec(&(&self.prompt, self.ajustes.semilla, i, t)),
        }
        .unwrap_or_default();
        ring::digest::digest(&ring::digest::SHA256, &v).as_ref()[..6].iter().map(|b| format!("{b:02x}")).collect()
    }

    fn comprobar(&self) -> Result<()> {
        ensure!(!self.nombre.trim().is_empty() && self.nombre.chars().count() <= 80, "la prueba necesita un nombre (80 letras como mucho)");
        ensure!(self.descripcion.chars().count() <= 300, "la descripción puede tener 300 letras como mucho");
        ensure!(self.prompt.contains(HUECO), "el prompt tiene que llevar {HUECO}, donde va cada texto");
        ensure!(!self.textos.is_empty(), "hace falta algún texto");
        ensure!(self.textos.len() <= 500, "como mucho, 500 textos");
        ensure!(self.textos.iter().all(|t| !t.texto.trim().is_empty()), "hay un texto vacío");
        if self.tipo == Tipo::Imagen {
            let t = self.imagen.context("falta el tamaño de la imagen")?;
            ensure!([t.ancho, t.alto].iter().all(|x| (256..=2048).contains(x) && x % 16 == 0), "el tamaño va de 256 a 2048 px, de 16 en 16");
            return Ok(());
        }
        ensure!(self.imagen.is_none(), "solo las de imagen llevan tamaño");
        let a = &self.ajustes;
        ensure!((0.0..=2.0).contains(&a.temperatura), "la temperatura va de 0 a 2");
        ensure!((1..=32768).contains(&a.max_tokens), "la respuesta puede tener entre 1 y 32768 tokens");
        ensure!((1024..=262_144).contains(&a.contexto), "el contexto va de 1024 a 262144 tokens");
        ensure!(a.max_tokens < a.contexto, "la respuesta no puede ser más larga que el contexto");
        Ok(())
    }
}

/// Un modelo que se puede probar.
#[derive(Clone, Serialize, Deserialize, PartialEq)]
pub struct Modelo {
    /// `gguf:<ruta dentro de Modelos>`, que carga el Sandbox; `swap:<nombre>`, que sirve Llama-Swap, o `flujo:<archivo>`, de
    /// ComfyUI.
    clave: String,
    nombre: String,
    variante: Option<String>,
    bytes: Option<u64>,
}

#[derive(Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Donde {
    Grafica,
    Cpu,
}

#[derive(Clone, Default, Serialize, Deserialize)]
pub struct Respuesta {
    texto: String,
    /// Segundos hasta la primera letra (sin lo que piensa) y hasta el final.
    primera_s: f64,
    total_s: f64,
    tokens: u32,
    /// Tokens por segundo mientras escribe.
    tps: f64,
    /// Ha llegado al tope de tokens.
    #[serde(default)]
    cortada: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    error: Option<String>,
    /// La imagen, en la carpeta del resultado. Su nombre lleva su huella: si se repite y sale igual, se llama igual.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    archivo: Option<String>,
}

/// Un modelo que ha pasado una prueba entera.
#[derive(Clone, Serialize, Deserialize)]
pub struct Pasada {
    id: String,
    cuando: f64,
    huella: String,
    /// La prueba tal como era.
    prueba: Prueba,
    modelo: Modelo,
    donde: Donde,
    carga_s: f64,
    /// Desde que no estaba cargado hasta tener entera la primera respuesta, y esa misma respuesta ya cargado.
    frio_s: f64,
    caliente_s: f64,
    tps: f64,
    /// Lo más que ha ocupado.
    vram_mb: u64,
    ram_mb: u64,
    /// Qué parte del modelo cabía en la gráfica, en %. Solo de los que carga el Sandbox.
    #[serde(default)]
    en_grafica: Option<u32>,
    /// Otro programa usaba la gráfica a la vez: los tiempos no son de fiar.
    #[serde(default)]
    acompanado: bool,
    respuestas: Vec<Respuesta>,
}

/// Si la respuesta de un modelo a un texto es buena, dicho por el usuario. Lo que no dice se marca solo en la interfaz: las que
/// son iguales que la referencia o iguales entre ellas.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Marca {
    pasada: String,
    texto: usize,
    bien: bool,
}

/// Los votos de antes: uno entre los que se comparaban o, sin `gana`, todos igual de bien.
#[derive(Deserialize)]
struct Voto {
    texto: usize,
    entre: Vec<String>,
    gana: Option<String>,
}

fn de_votos(l: Vec<Voto>) -> Vec<Marca> {
    let mut m: Vec<Marca> = Vec::new();
    for v in l {
        for pasada in v.gana.map_or(v.entre, |g| vec![g]) {
            if !m.iter().any(|x| x.pasada == pasada && x.texto == v.texto) {
                m.push(Marca { pasada, texto: v.texto, bien: true });
            }
        }
    }
    m
}

/// Lo que hay en la carpeta de resultados que no es un resultado.
const APARTE: [&str; 2] = ["votos", "marcas"];

#[derive(Default)]
pub struct Sandbox {
    marcha: Mutex<Option<pasar::Marcha>>,
    /// Para leer y escribir los archivos de uno en uno.
    archivos: Mutex<()>,
}

// ---------- Los archivos ----------

fn valido(id: &str) -> bool {
    !id.is_empty() && id.len() <= 90 && id.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

/// Un nombre de archivo a partir de un texto: minúsculas sin acentos, números y guiones.
fn limpio(s: &str) -> String {
    let mut out = String::new();
    for c in s.to_lowercase().chars() {
        let c = match c {
            'á' | 'à' | 'ä' | 'â' => 'a',
            'é' | 'è' | 'ë' | 'ê' => 'e',
            'í' | 'ì' | 'ï' | 'î' => 'i',
            'ó' | 'ò' | 'ö' | 'ô' => 'o',
            'ú' | 'ù' | 'ü' | 'û' => 'u',
            'ñ' => 'n',
            c if c.is_ascii_alphanumeric() => c,
            _ => '-',
        };
        if c != '-' || !(out.is_empty() || out.ends_with('-')) {
            out.push(c);
        }
        if out.len() >= 50 {
            break;
        }
    }
    let out = out.trim_end_matches('-').to_string();
    if out.is_empty() { "prueba".into() } else { out }
}

struct Carpetas {
    pruebas: PathBuf,
    resultados: PathBuf,
    /// Los flujos de ComfyUI ya convertidos.
    flujos: PathBuf,
}

impl Carpetas {
    fn de(app: &App) -> Self {
        let s = app.raiz.raiz.join("Sandbox");
        Carpetas { pruebas: s.join("Pruebas"), resultados: s.join("Resultados"), flujos: s.join("Flujos") }
    }

    fn prueba(&self, id: &str) -> Result<PathBuf> {
        ensure!(valido(id), "no existe esa prueba");
        Ok(self.pruebas.join(format!("{id}.json")))
    }

    fn leer(&self, id: &str) -> Result<Prueba> {
        let mut p: Prueba = serde_json::from_slice(&std::fs::read(self.prueba(id)?).context("no existe esa prueba")?).context("la prueba no se entiende")?;
        p.id = id.into();
        Ok(p)
    }

    /// La primera vez, las de ejemplo.
    fn estrenar(&self) -> Result<()> {
        if self.pruebas.is_dir() {
            return Ok(());
        }
        std::fs::create_dir_all(&self.pruebas)?;
        for p in serde_json::from_str::<Vec<Prueba>>(EJEMPLOS)? {
            escribir(&self.pruebas.join(format!("{}.json", limpio(&p.nombre))), &p)?;
        }
        Ok(())
    }

    fn pasadas(&self, id: &str) -> Vec<Pasada> {
        let mut v: Vec<Pasada> =
            jsons(&self.resultados.join(id)).into_iter().filter(|f| !APARTE.iter().any(|a| f.ends_with(format!("{a}.json")))).filter_map(|f| serde_json::from_slice(&std::fs::read(f).ok()?).ok()).collect();
        v.sort_by(|a, b| b.cuando.total_cmp(&a.cuando));
        v
    }

    fn marcas(&self, id: &str) -> Vec<Marca> {
        let d = self.resultados.join(id);
        match std::fs::read(d.join("marcas.json")) {
            Ok(b) => serde_json::from_slice(&b).unwrap_or_default(),
            Err(_) => std::fs::read(d.join("votos.json")).ok().and_then(|b| serde_json::from_slice(&b).ok()).map(de_votos).unwrap_or_default(),
        }
    }

    fn guardar_marcas(&self, id: &str, l: &[Marca]) -> Result<()> {
        let d = self.resultados.join(id);
        std::fs::create_dir_all(&d)?;
        escribir(&d.join("marcas.json"), &l)
    }

    fn guardar_pasada(&self, p: &Pasada) -> Result<()> {
        let d = self.resultados.join(&p.prueba.id);
        std::fs::create_dir_all(&d)?;
        // Si ya la había pasado y responde lo mismo, lo que se dijo de esa respuesta sigue valiendo.
        let antes = self.pasadas(&p.prueba.id).into_iter().find(|x| x.huella == p.huella && x.modelo.clave == p.modelo.clave && x.donde == p.donde);
        escribir(&d.join(format!("{}.json", p.id)), p)?;
        if let Some(a) = antes {
            let mut l = self.marcas(&p.prueba.id);
            let nuevas = heredadas(&l, &a, p);
            if !nuevas.is_empty() {
                l.extend(nuevas);
                self.guardar_marcas(&p.prueba.id, &l)?;
            }
        }
        Ok(())
    }
}

/// Las marcas de una pasada que valen para otra del mismo modelo: las de las respuestas que no han cambiado.
fn heredadas(l: &[Marca], antes: &Pasada, ahora: &Pasada) -> Vec<Marca> {
    let igual = |i: usize| matches!((antes.respuestas.get(i), ahora.respuestas.get(i)), (Some(a), Some(b)) if a.error.is_none() && b.error.is_none() && a.texto == b.texto && a.archivo == b.archivo);
    l.iter().filter(|m| m.pasada == antes.id && igual(m.texto)).map(|m| Marca { pasada: ahora.id.clone(), ..m.clone() }).collect()
}

fn jsons(dir: &Path) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e == "json")).collect();
    v.sort();
    v
}

// ---------- Los modelos que se pueden probar ----------

fn de_llama_swap(app: &App) -> Vec<(String, bool)> {
    let config = crate::llm::motor(app).and_then(|(p, _)| std::fs::read_to_string(p.carpeta(&app.raiz).join(app.raiz.expandir(p.modelos_en.first()?))).ok());
    klab_core::modelos::de_llama_swap(&config.unwrap_or_default())
}

/// Si un modelo de Llama-Swap tiene su variante sin pensar.
fn sin_pensar(app: &App, modelo: &str) -> bool {
    de_llama_swap(app).iter().any(|(m, si)| m == modelo && *si)
}

fn modelos(app: &App, tipo: Tipo) -> Vec<Modelo> {
    if tipo == Tipo::Imagen {
        return comfy::modelos(app);
    }
    let (raiz, manifiestos) = (app.raiz.raiz.join("Modelos"), app.manifiestos());
    let motores: Vec<&str> = manifiestos.iter().filter(|p| p.categoria == "Motores").map(|p| p.id.as_str()).collect();
    let mut v: Vec<Modelo> = app
        .detalles
        .modelos(&manifiestos, &app.raiz, false)
        .into_iter()
        // Los de los motores se prueban con su motor, que los carga como hay que cargarlos.
        .filter(|m| m.formato == "gguf" && m.grupo == "Texto" && !m.nombre.to_lowercase().contains("mmproj") && !m.usan.iter().any(|u| motores.contains(&u.as_str())))
        .filter_map(|m| {
            let r = Path::new(&m.ruta).strip_prefix(&raiz).ok()?.display().to_string();
            Some(Modelo { clave: format!("gguf:{r}"), nombre: m.nombre, variante: m.variante, bytes: Some(m.bytes) })
        })
        .collect();
    v.extend(de_llama_swap(app).into_iter().map(|(m, _)| Modelo { clave: format!("swap:{m}"), nombre: m, variante: None, bytes: None }));
    v
}

// ---------- Las órdenes ----------

fn texto<'a>(a: &'a Value, k: &str) -> Result<&'a str> {
    a.get(k).and_then(Value::as_str).with_context(|| format!("falta {k}"))
}

fn args<T: for<'de> Deserialize<'de>>(a: &Value, k: &str) -> Result<T> {
    serde_json::from_value(a.get(k).cloned().unwrap_or_default()).with_context(|| format!("{k}: datos no válidos"))
}

pub fn orden(handle: &AppHandle, orden: &str, a: &Value) -> Result<Value> {
    let app = handle.state::<App>();
    let (c, s) = (Carpetas::de(&app), &app.sandbox);
    let _uno = s.archivos.lock().unwrap();
    match orden {
        // Las pruebas que hay y lo que está en marcha.
        "sandbox" => {
            c.estrenar()?;
            let lista: Vec<Value> = jsons(&c.pruebas)
                .iter()
                .filter_map(|f| f.file_stem()?.to_str().map(str::to_string))
                .filter_map(|id| c.leer(&id).ok())
                .map(|p| {
                    let h = p.huella();
                    let mut m: Vec<String> = c.pasadas(&p.id).into_iter().filter(|x| x.huella == h).map(|x| x.modelo.nombre).collect();
                    m.sort();
                    m.dedup();
                    json!({ "id": p.id, "tipo": p.tipo, "nombre": p.nombre, "descripcion": p.descripcion, "prompt": p.prompt, "primero": p.textos.first().map(|t| &t.texto), "textos": p.textos.len(), "modelos": m })
                })
                .collect();
            Ok(json!({ "pruebas": lista, "marcha": s.ver() }))
        }
        "sandbox_marcha" => Ok(json!(s.ver())),
        "sandbox_modelos" => Ok(json!(modelos(&app, args(a, "tipo")?))),
        "sandbox_prueba" => {
            let p = c.leer(texto(a, "id")?)?;
            Ok(json!({ "huella": p.huella(), "pasadas": c.pasadas(&p.id), "marcas": c.marcas(&p.id), "prueba": p }))
        }
        "sandbox_guardar" => {
            let mut p: Prueba = args(a, "prueba")?;
            (p.nombre, p.descripcion) = (p.nombre.trim().into(), p.descripcion.trim().into());
            p.comprobar()?;
            std::fs::create_dir_all(&c.pruebas)?;
            if p.id.is_empty() {
                let base = limpio(&p.nombre);
                let libre = |i: &String| !c.pruebas.join(format!("{i}.json")).exists() && !c.resultados.join(i).exists();
                p.id = (1..).map(|n| if n == 1 { base.clone() } else { format!("{base}-{n}") }).find(libre).unwrap_or(base.clone());
            } else {
                ensure!(c.leer(&p.id)?.tipo == p.tipo, "el tipo de una prueba no se cambia");
            }
            escribir(&c.prueba(&p.id)?, &p)?;
            Ok(json!(p.id))
        }
        // Una prueba con todos sus resultados. La interfaz ya ha preguntado.
        "sandbox_borrar" => {
            let p = c.leer(texto(a, "id")?)?;
            ensure!(!s.en_marcha(&p.id), "esa prueba está en marcha");
            let r = c.resultados.join(&p.id);
            if r.is_dir() {
                std::fs::remove_dir_all(r)?;
            }
            std::fs::remove_file(c.prueba(&p.id)?)?;
            Ok(Value::Null)
        }
        "sandbox_quitar" => {
            let (p, x) = (c.leer(texto(a, "id")?)?, texto(a, "pasada")?);
            ensure!(valido(x) && !APARTE.contains(&x), "no existe ese resultado");
            std::fs::remove_file(c.resultados.join(&p.id).join(format!("{x}.json"))).context("no existe ese resultado")?;
            let imagenes = c.resultados.join(&p.id).join(x);
            if imagenes.is_dir() {
                std::fs::remove_dir_all(imagenes)?;
            }
            let mut l = c.marcas(&p.id);
            let n = l.len();
            l.retain(|m| m.pasada != x);
            if l.len() != n {
                c.guardar_marcas(&p.id, &l)?;
            }
            Ok(Value::Null)
        }
        // Cuáles son buenas en un texto, y cuáles no.
        "sandbox_marcar" => {
            let p = c.leer(texto(a, "id")?)?;
            let nuevas: Vec<Marca> = args(a, "marcas")?;
            let hay = c.pasadas(&p.id);
            ensure!(nuevas.iter().all(|m| hay.iter().any(|x| x.id == m.pasada && m.texto < x.respuestas.len())), "no existe esa respuesta");
            let mut l = c.marcas(&p.id);
            l.retain(|x| !nuevas.iter().any(|n| n.pasada == x.pasada && n.texto == x.texto));
            l.extend(nuevas);
            c.guardar_marcas(&p.id, &l)?;
            Ok(json!(l))
        }
        "sandbox_pasar" => {
            #[derive(Deserialize)]
            struct Elegido {
                clave: String,
                donde: Donde,
            }
            let p = c.leer(texto(a, "id")?)?;
            p.comprobar()?;
            let hay: BTreeMap<String, Modelo> = modelos(&app, p.tipo).into_iter().map(|m| (m.clave.clone(), m)).collect();
            let mut l: Vec<(Modelo, Donde)> = Vec::new();
            for e in args::<Vec<Elegido>>(a, "modelos")? {
                let m = hay.get(&e.clave).with_context(|| format!("no existe el modelo {}", e.clave))?;
                if !l.iter().any(|(x, d)| x == m && *d == e.donde) {
                    l.push((m.clone(), e.donde));
                }
            }
            ensure!(!l.is_empty(), "elige algún modelo");
            pasar::empezar(handle, p, l)?;
            Ok(Value::Null)
        }
        "sandbox_parar" => {
            s.parar();
            Ok(Value::Null)
        }
        _ => bail!("orden desconocida: {orden}"),
    }
}

fn id_de_pasada(m: &Modelo) -> String {
    format!("{}-{}", (ahora() * 1000.0) as u64, limpio(&m.nombre))
}

/// Una imagen de un resultado, para la web.
pub fn archivo(app: &App, prueba: &str, pasada: &str, nombre: &str) -> Option<Vec<u8>> {
    let tallo = nombre.strip_suffix(".webp")?;
    if !valido(prueba) || !valido(pasada) || !valido(tallo) {
        return None;
    }
    std::fs::read(Carpetas::de(app).resultados.join(prueba).join(pasada).join(nombre)).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn los_ejemplos_valen() {
        let l: Vec<Prueba> = serde_json::from_str(EJEMPLOS).unwrap();
        assert!(l.len() >= 2);
        l.iter().for_each(|p| p.comprobar().unwrap());
        // La huella de las de texto no puede cambiar: los resultados guardados dejarían de valer.
        assert_eq!(l[0].huella(), "5bcf5df910c5");
    }

    #[test]
    fn la_huella_solo_mira_lo_que_cambia_la_respuesta() {
        let p: Prueba = serde_json::from_value(json!({ "nombre": "a", "prompt": "x {texto}", "textos": [{ "texto": "uno" }] })).unwrap();
        let mut q = p.clone();
        (q.nombre, q.textos[0].referencia) = ("b".into(), "r".into());
        assert_eq!(p.huella(), q.huella());
        q.ajustes.pensar = true;
        assert_ne!(p.huella(), q.huella());
        q = p.clone();
        q.textos[0].texto = "dos".into();
        assert_ne!(p.huella(), q.huella());
    }

    #[test]
    fn los_votos_de_antes_valen() {
        let v: Vec<Voto> = serde_json::from_value(json!([
            { "huella": "h", "texto": 3, "entre": ["a", "b"], "gana": "a" },
            { "huella": "h", "texto": 4, "entre": ["a", "b"], "gana": null },
            { "huella": "h", "texto": 4, "entre": ["b", "c"], "gana": "b" },
        ]))
        .unwrap();
        let m: Vec<_> = de_votos(v).into_iter().map(|m| (m.pasada, m.texto, m.bien)).collect();
        assert_eq!(m, [("a".into(), 3, true), ("a".into(), 4, true), ("b".into(), 4, true)]);
    }

    #[test]
    fn nombres_de_archivo() {
        assert_eq!(limpio("Traducción: inglés → español"), "traduccion-ingles-espanol");
        assert_eq!(limpio("¿?"), "prueba");
        assert!(valido(&limpio("Ñandú 2")));
        assert!(!valido("..\\x") && !valido("a/b") && !valido(""));
    }
}
