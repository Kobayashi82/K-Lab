//! El Sandbox: comparar modelos con las mismas pruebas. Una prueba es un prompt con `{texto}` y una lista de textos; se
//! guarda en `Sandbox\Pruebas` y vale para cualquier modelo. Cada vez que un modelo pasa una prueba queda un archivo en
//! `Sandbox\Resultados\<prueba>`, con lo que se le preguntó, lo que respondió y lo que tardó y ocupó: un modelo nuevo se
//! pasa solo y se compara con los de antes.
//!
//! Solo se comparan resultados con la misma huella (el mismo prompt, los mismos textos y los mismos ajustes): si la prueba
//! cambia, los de antes se siguen viendo, pero aparte.

mod comfy;
mod decidir;
mod embeddings;
mod partidas;
mod pasar;
mod voz;

pub use comfy::{Comfy, para_lanzar};
pub use pasar::atar;
pub use voz::candidatos_con;

use partidas::Que;

use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail, ensure};
use klab_core::{apunta, guardado::{self, escribir}};
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tauri::{AppHandle, Manager};

use crate::{App, novedades::ahora};

/// Donde va cada texto en el prompt.
const HUECO: &str = "{texto}";
/// Las que admite el flujo que más (el de Flux 2 de varias).
const MAX_IMAGENES: usize = 10;
/// Sobre las que se puede preguntar a la vez: cada una ocupa más de mil tokens.
const MAX_PARA_VER: usize = 4;
/// Lo que puede ocupar una imagen de partida. La interfaz las deja en un megapíxel, que en PNG no pasa de 4 MB.
const MAX_BYTES_IMAGEN: usize = 12 << 20;
/// Un audio de 5 minutos, como los deja la interfaz.
const MAX_BYTES_AUDIO: usize = 10 << 20;
/// Las que hay al estrenar el Sandbox.
const EJEMPLOS: &str = include_str!("sandbox/ejemplos.json");

#[derive(Clone, Serialize, Deserialize)]
pub struct Texto {
    texto: String,
    /// La letra, en las de música. Sin ella, es instrumental; el texto es el estilo.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    letra: String,
    /// Una respuesta buena, para tenerla al lado al comparar. No se le enseña al modelo.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    referencia: String,
    /// Las imágenes de las que parte, en las de edición, o sobre las que se pregunta, en las de texto: sus archivos en `Pruebas\Imagenes`. El nombre es su huella.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    imagenes: Vec<String>,
    /// Lo que hay que oír, en las de oír: su archivo en `Pruebas\Audios`. El texto es lo que dice, para puntuar: si se
    /// corrige, los resultados de antes siguen valiendo.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    audio: Option<String>,
    /// Qué documentos responden a la pregunta, en las de embeddings. Como la referencia: si se corrige, los resultados de
    /// antes siguen valiendo y solo cambia su nota.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    buenos: Vec<usize>,
    /// La respuesta buena a cada pregunta, en las de decidir: `si`, `no` o la clave de una opción; vacía, la que no se
    /// puntúa. Como la referencia: corregirla solo cambia la nota.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    correctas: Vec<String>,
}

/// Una pregunta cerrada de las de decidir: la misma para todos los documentos.
#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub struct Pregunta {
    tipo: TipoPregunta,
    texto: String,
    /// Entre las que se elige, o los niveles, de menos a más. Las de sí o no no llevan.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    opciones: Vec<Opcion>,
}

#[derive(Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TipoPregunta {
    Sino,
    Elegir,
    /// Uno de unos niveles en orden: la nota cuenta también lo lejos que se queda.
    Nivel,
}

#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub struct Opcion {
    clave: String,
    /// Lo que quiere decir, si el nombre no basta.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    descripcion: String,
}

/// Lo que ha decidido un modelo en una pregunta.
#[derive(Clone, Default, Serialize, Deserialize)]
pub struct Decision {
    /// `si`, `no` o la clave de una opción. Vacía, si no ha respondido a esa.
    eleccion: String,
    /// Cuánto cree en cada opción, en su orden (en las de sí o no, primero sí). Los modelos de lenguaje no lo dicen.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    probabilidades: Vec<f64>,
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
    /// Una o varias imágenes y una instrucción.
    Edicion,
    /// Un prompt y, si se quiere, la imagen del principio y la del final.
    Video,
    /// Unos documentos y unas preguntas: cuál es el que responde a cada una.
    Embeddings,
    /// Un texto y que lo diga en voz alta.
    Hablar,
    /// Un audio y que escriba lo que dice.
    Oir,
    /// Un estilo y, si se canta, una letra.
    Musica,
    /// Una imagen, y que deje solo lo de delante.
    Fondo,
    /// Una imagen, y que la haga más grande.
    Ampliar,
    /// Un documento y unas preguntas cerradas: qué responde a cada una y con qué seguridad.
    Decidir,
}

#[derive(Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Tamano {
    ancho: u32,
    alto: u32,
}

/// La voz que hay que clonar: su archivo en `Pruebas\Audios` y, si se quiere, lo que dice, que algunos motores lo piden.
#[derive(Clone, Serialize, Deserialize)]
pub struct Muestra {
    audio: String,
    #[serde(default)]
    texto: String,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Prueba {
    #[serde(default)]
    id: String,
    #[serde(default)]
    tipo: Tipo,
    /// El tamaño, en las de imagen y en las de vídeo que no parten de una.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    imagen: Option<Tamano>,
    /// Las veces que crece cada lado, en las de ampliar.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    aumento: Option<u32>,
    /// Lo que dura cada uno, en las de vídeo y de música.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    segundos: Option<u32>,
    /// El idioma que se le dice al motor, en las de voz. Sin él, lo reconoce solo.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    idioma: Option<String>,
    /// En las de hablar, si todos tienen que hablar con la misma voz.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    muestra: Option<Muestra>,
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
    /// Entre los que se busca, en las de embeddings.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    documentos: Vec<String>,
    /// Lo que se pregunta de cada documento, en las de decidir.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    preguntas: Vec<Pregunta>,
}

impl Prueba {
    /// Lo que hace que dos resultados se puedan comparar. El nombre, la descripción y las referencias no cuentan.
    fn huella(&self) -> String {
        let t: Vec<&str> = self.textos.iter().map(|t| t.texto.as_str()).collect();
        // Las de texto, igual que antes de que hubiera tipos: sus resultados siguen valiendo.
        let v = match self.tipo {
            Tipo::Texto if self.imagenes() == 0 => serde_json::to_vec(&(&self.prompt, &self.sistema, &self.ajustes, t)),
            Tipo::Texto => serde_json::to_vec(&(&self.prompt, &self.sistema, &self.ajustes, t, self.textos.iter().map(|t| &t.imagenes).collect::<Vec<_>>())),
            Tipo::Imagen => serde_json::to_vec(&(&self.prompt, self.ajustes.semilla, self.imagen, t)),
            Tipo::Video => serde_json::to_vec(&(&self.prompt, self.ajustes.semilla, self.imagen, self.segundos, t, self.textos.iter().map(|t| &t.imagenes).collect::<Vec<_>>())),
            Tipo::Embeddings => serde_json::to_vec(&(&self.prompt, self.ajustes.contexto, t, &self.documentos)),
            Tipo::Hablar => match &self.muestra {
                None => serde_json::to_vec(&(self.ajustes.semilla, &self.idioma, t)),
                Some(m) => serde_json::to_vec(&(self.ajustes.semilla, &self.idioma, t, m)),
            },
            Tipo::Musica => serde_json::to_vec(&(&self.prompt, self.ajustes.semilla, self.segundos, &self.idioma, self.textos.iter().map(|t| (&t.texto, &t.letra)).collect::<Vec<_>>())),
            Tipo::Oir => serde_json::to_vec(&(&self.idioma, self.textos.iter().map(|t| &t.audio).collect::<Vec<_>>())),
            // El texto es solo una nota para el que mira.
            Tipo::Fondo | Tipo::Ampliar => serde_json::to_vec(&(self.aumento, self.textos.iter().map(|t| &t.imagenes).collect::<Vec<_>>())),
            Tipo::Edicion => serde_json::to_vec(&(&self.prompt, self.ajustes.semilla, t, self.textos.iter().map(|t| &t.imagenes).collect::<Vec<_>>())),
            // Las respuestas buenas no: corregirlas solo cambia la nota.
            Tipo::Decidir => serde_json::to_vec(&("decidir", &self.idioma, &self.preguntas, t)),
        }
        .unwrap_or_default();
        ring::digest::digest(&ring::digest::SHA256, &v).as_ref()[..6].iter().map(|b| format!("{b:02x}")).collect()
    }

    /// Las que lleva el caso que más.
    fn imagenes(&self) -> usize {
        self.textos.iter().map(|t| t.imagenes.len()).max().unwrap_or(0)
    }

    fn comprobar(&self) -> Result<()> {
        ensure!(!self.nombre.trim().is_empty() && self.nombre.chars().count() <= 80, "la prueba necesita un nombre (80 letras como mucho)");
        ensure!(self.descripcion.chars().count() <= 300, "la descripción puede tener 300 letras como mucho");
        ensure!(self.prompt.contains(HUECO), "el prompt tiene que llevar {HUECO}, donde va cada texto");
        ensure!(!self.textos.is_empty(), "hace falta algún texto");
        ensure!(self.textos.len() <= 500, "como mucho, 500 textos");
        let sin_instruccion = matches!(self.tipo, Tipo::Fondo | Tipo::Ampliar);
        ensure!(sin_instruccion || self.textos.iter().all(|t| !t.texto.trim().is_empty()), "hay un texto vacío");
        ensure!(if self.tipo == Tipo::Ampliar { matches!(self.aumento, Some(2 | 4)) } else { self.aumento.is_none() }, "ampliar es 2 o 4 veces, y solo en las de ampliar");
        ensure!(sin_instruccion || matches!(self.tipo, Tipo::Texto | Tipo::Edicion | Tipo::Video) || self.imagenes() == 0, "esas pruebas no llevan imágenes");
        ensure!(self.tipo == Tipo::Decidir || (self.preguntas.is_empty() && self.textos.iter().all(|t| t.correctas.is_empty())), "solo las de decidir llevan preguntas cerradas");
        if self.tipo == Tipo::Decidir {
            return decidir::comprobar(self);
        }
        if self.tipo == Tipo::Texto && self.imagenes() > 0 {
            ensure!(self.imagenes() <= MAX_PARA_VER && self.textos.iter().all(|t| !t.imagenes.is_empty()), "si se pregunta sobre imágenes, cada pregunta lleva entre 1 y {MAX_PARA_VER}");
        }
        let de_voz = matches!(self.tipo, Tipo::Hablar | Tipo::Oir | Tipo::Musica);
        ensure!(self.tipo == Tipo::Musica || self.textos.iter().all(|t| t.letra.is_empty()), "solo las de música llevan letra");
        ensure!(de_voz || self.idioma.is_none(), "solo las de voz llevan idioma");
        ensure!(self.tipo == Tipo::Hablar || self.muestra.is_none(), "solo las de hablar clonan una voz");
        ensure!(self.idioma.as_deref().is_none_or(|i| i.len() == 2 && i.bytes().all(|b| b.is_ascii_lowercase())), "el idioma son dos letras: es, en...");
        ensure!(self.textos.iter().all(|t| t.audio.is_some() == (self.tipo == Tipo::Oir)), "{}", if self.tipo == Tipo::Oir { "hay un caso sin audio" } else { "solo las de oír parten de un audio" });
        if de_voz {
            ensure!(self.imagen.is_none() && self.documentos.is_empty(), "las de voz y de música solo llevan textos");
            if self.tipo == Tipo::Musica {
                ensure!(self.segundos.is_some_and(|s| (10..=240).contains(&s)), "una canción puede durar de 10 a 240 segundos");
            } else {
                ensure!(self.segundos.is_none(), "las de voz no llevan duración");
            }
            ensure!(self.textos.iter().all(|t| t.texto.chars().count().max(t.letra.chars().count()) <= 5000), "cada texto puede tener 5000 letras como mucho");
            return Ok(());
        }
        ensure!(self.tipo == Tipo::Video || self.segundos.is_none(), "solo las de vídeo llevan duración");
        if self.tipo == Tipo::Video {
            let n = self.imagenes();
            ensure!(n <= 2 && self.textos.iter().all(|t| t.imagenes.len() == n), "todos los vídeos tienen que partir de lo mismo: solo el prompt, la imagen del principio, o la del principio y la del final");
            ensure!(self.segundos.is_some_and(|s| (1..=15).contains(&s)), "la duración va de 1 a 15 segundos");
            match self.imagen {
                // De 64 en 64: LTX hace primero uno de la mitad.
                Some(t) if n == 0 => ensure!([t.ancho, t.alto].iter().all(|x| (256..=1920).contains(x) && x % 64 == 0), "el tamaño va de 256 a 1920 px, de 64 en 64"),
                None if n > 0 => {}
                _ => bail!("el tamaño lo da la imagen del principio o, si no hay, la prueba"),
            }
            return Ok(());
        }
        ensure!(self.tipo == Tipo::Embeddings || self.documentos.is_empty(), "solo las de embeddings llevan documentos");
        if self.tipo == Tipo::Imagen {
            let t = self.imagen.context("falta el tamaño de la imagen")?;
            ensure!([t.ancho, t.alto].iter().all(|x| (256..=2048).contains(x) && x % 16 == 0), "el tamaño va de 256 a 2048 px, de 16 en 16");
            return Ok(());
        }
        ensure!(self.imagen.is_none(), "solo las de imagen llevan tamaño");
        if sin_instruccion {
            ensure!(self.textos.iter().all(|t| t.imagenes.len() == 1), "cada caso es una imagen");
            return Ok(());
        }
        if self.tipo == Tipo::Edicion {
            ensure!(self.textos.iter().all(|t| !t.imagenes.is_empty()), "hay un caso sin imagen");
            ensure!(self.imagenes() <= MAX_IMAGENES, "como mucho, {MAX_IMAGENES} imágenes en cada caso");
            return Ok(());
        }
        if self.tipo == Tipo::Embeddings {
            let n = self.documentos.len();
            ensure!((2..=200).contains(&n), "hacen falta entre 2 y 200 documentos");
            ensure!(self.documentos.iter().all(|d| !d.trim().is_empty()), "hay un documento vacío");
            ensure!(self.textos.iter().all(|t| !t.buenos.is_empty() && t.buenos.iter().all(|b| *b < n)), "hay una pregunta sin el documento que la responde");
            ensure!((512..=8192).contains(&self.ajustes.contexto), "el contexto va de 512 a 8192 tokens");
            return Ok(());
        }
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
    /// `gguf:<ruta dentro de Modelos>`, que carga el Sandbox; `swap:<nombre>`, que sirve Llama-Swap; `flujo:<archivo>`, de
    /// ComfyUI, o `voz:<motor>:<voz>`.
    clave: String,
    nombre: String,
    variante: Option<String>,
    bytes: Option<u64>,
    /// Por qué no se puede usar en esta prueba: se enseña en gris.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    motivo: Option<String>,
    /// Dónde va, si no se puede elegir.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    donde: Option<Donde>,
    /// Los sitios entre los que se puede elegir, en los de voz; el primero es el suyo.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    va_en: Vec<Donde>,
    /// Las voces entre las que se puede elegir. La elegida va en la clave.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    voces: Vec<String>,
    /// Hay que decirle el idioma, porque no lo reconoce.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pide_idioma: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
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
    /// Todos los documentos, del más parecido a la pregunta al que menos, y cuánto se parece cada uno.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    orden: Vec<(u32, f64)>,
    /// Lo que dura el audio, en las de voz.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    audio_s: Option<f64>,
    /// Cómo de fuerte suena, en decibelios, en las de hablar.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    nivel: Option<f64>,
    /// Lo que ha decidido en cada pregunta, en las de decidir.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    decisiones: Vec<Decision>,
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
    /// En las de embeddings, documentos por segundo; en las de voz, segundos de audio por segundo.
    tps: f64,
    /// Lo que mide cada vector, en las de embeddings.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    dimensiones: Option<u32>,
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
const APARTE: [&str; 3] = ["votos", "marcas", "visto"];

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

/// El principio del SHA-256, en hexadecimal.
fn huella_de(b: &[u8], bytes: usize) -> String {
    ring::digest::digest(&ring::digest::SHA256, b).as_ref()[..bytes].iter().map(|b| format!("{b:02x}")).collect()
}

/// Ancho y alto de un PNG, que van al principio.
fn medidas_png(b: &[u8]) -> Option<(u32, u32)> {
    let n = |i: usize| Some(u32::from_be_bytes(b.get(i..i + 4)?.try_into().ok()?));
    (b.starts_with(b"\x89PNG\r\n\x1a\n") && b.get(12..16)? == b"IHDR").then(|| n(16).zip(n(20)))?
}

struct Carpetas {
    pruebas: PathBuf,
    resultados: PathBuf,
    /// Los flujos de ComfyUI ya convertidos.
    flujos: PathBuf,
    /// Las imágenes de las que parten las pruebas de edición.
    imagenes: PathBuf,
    /// Los audios de las de transcribir y las voces que hay que clonar.
    audios: PathBuf,
    /// Los motores de voz que se están probando.
    candidatos: PathBuf,
}

impl Carpetas {
    fn de(app: &App) -> Self {
        let s = app.raiz.raiz.join("Sandbox");
        Carpetas { pruebas: s.join("Pruebas"), resultados: s.join("Resultados"), flujos: s.join("Flujos"), imagenes: s.join(r"Pruebas\Imagenes"), audios: s.join(r"Pruebas\Audios"), candidatos: s.join("Candidatos") }
    }

    /// Guarda una imagen de partida y devuelve su nombre. La misma, dos veces, es un solo archivo.
    fn guardar_imagen(&self, b: &[u8]) -> Result<String> {
        ensure!(b.len() <= MAX_BYTES_IMAGEN, "la imagen es demasiado grande");
        let (ancho, alto) = medidas_png(b).context("no es una imagen PNG")?;
        ensure!([ancho, alto].iter().all(|x| (256..=4096).contains(x)), "la imagen tiene que medir al menos 256 px de lado");
        guardar_una(&self.imagenes, b, "png")
    }

    fn guardar_audio(&self, b: &[u8], muestra: bool) -> Result<String> {
        ensure!(b.len() <= MAX_BYTES_AUDIO, "el audio es demasiado largo");
        voz::comprobar_audio(b, muestra)?;
        guardar_una(&self.audios, b, "wav")
    }

    fn audio(&self, nombre: &str) -> Result<PathBuf> {
        ensure!(voz::nombre_valido(nombre), "no existe ese audio");
        let f = self.audios.join(nombre);
        ensure!(f.is_file(), "falta un audio de la prueba: {nombre}");
        Ok(f)
    }

    fn imagen(&self, nombre: &str) -> Result<PathBuf> {
        ensure!(nombre.strip_suffix(".png").is_some_and(valido), "no existe esa imagen");
        let f = self.imagenes.join(nombre);
        ensure!(f.is_file(), "falta una imagen de la prueba: {nombre}");
        Ok(f)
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
        if d.join("marcas.json").is_file() {
            return guardado::leer(&d.join("marcas.json"));
        }
        std::fs::read(d.join("votos.json")).ok().and_then(|b| serde_json::from_slice(&b).ok()).map(de_votos).unwrap_or_default()
    }

    /// Cuándo abrió el usuario sus resultados por última vez. Nada, si son de antes de que se apuntara.
    fn visto(&self, id: &str) -> Option<f64> {
        std::fs::read(self.resultados.join(id).join("visto.json")).ok().and_then(|b| serde_json::from_slice(&b).ok())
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
        if self.visto(&p.prueba.id).is_none() {
            escribir(&d.join("visto.json"), &0.0)?;
        }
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

/// Guarda un archivo con su huella por nombre: el mismo, dos veces, es uno solo.
fn guardar_una(dir: &Path, b: &[u8], ext: &str) -> Result<String> {
    let n = format!("{}.{ext}", huella_de(b, 12));
    std::fs::create_dir_all(dir)?;
    let f = dir.join(&n);
    if !f.is_file() {
        let a_medias = f.with_extension("tmp");
        std::fs::write(&a_medias, b)?;
        std::fs::rename(a_medias, f)?;
    }
    Ok(n)
}

fn jsons(dir: &Path) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e == "json")).collect();
    v.sort();
    v
}

// ---------- Los modelos que se pueden probar ----------

fn config_de_llama_swap(app: &App) -> String {
    crate::llm::motor(app).and_then(|(p, _)| std::fs::read_to_string(p.carpeta(&app.raiz).join(app.raiz.expandir(p.modelos_en.first()?))).ok()).unwrap_or_default()
}

fn de_llama_swap(app: &App) -> Vec<(String, bool)> {
    klab_core::modelos::de_llama_swap(&config_de_llama_swap(app))
}

/// Si un modelo de Llama-Swap tiene su variante sin pensar.
fn sin_pensar(app: &App, modelo: &str) -> bool {
    de_llama_swap(app).iter().any(|(m, si)| m == modelo && *si)
}

/// `imagenes`: las que lleva cada caso, en las de edición. `aumento`, en las de ampliar. `idioma` y `clonar`, en las de voz.
fn modelos(app: &App, tipo: Tipo, imagenes: usize, aumento: u32, idioma: Option<&str>, clonar: bool) -> Vec<Modelo> {
    if matches!(tipo, Tipo::Imagen | Tipo::Edicion | Tipo::Video | Tipo::Fondo | Tipo::Ampliar) {
        return comfy::modelos(app, tipo, imagenes, aumento);
    }
    if matches!(tipo, Tipo::Hablar | Tipo::Oir | Tipo::Musica) {
        return voz::modelos(app, tipo, idioma, clonar);
    }
    // Los de decidir, y los de lenguaje para tener con qué compararlos.
    let mut v = if tipo == Tipo::Decidir { voz::modelos(app, tipo, idioma, false) } else { Vec::new() };
    const NO_VE: &str = "no ve imágenes";
    let ver = tipo == Tipo::Texto && imagenes > 0;
    let (raiz, manifiestos) = (app.raiz.raiz.join("Modelos"), app.manifiestos());
    let motores: Vec<&str> = manifiestos.iter().filter(|p| p.categoria == "Motores").map(|p| p.id.as_str()).collect();
    v.extend(app
        .detalles
        .modelos(&manifiestos, &app.raiz, false)
        .into_iter()
        // Los de los motores se prueban con su motor, que los carga como hay que cargarlos.
        .filter(|m| m.formato == "gguf" && m.grupo == "Texto" && !m.nombre.to_lowercase().contains("mmproj") && !m.usan.iter().any(|u| motores.contains(&u.as_str())))
        .filter_map(|m| {
            let r = Path::new(&m.ruta).strip_prefix(&raiz).ok()?.display().to_string();
            let motivo = match (tipo, embeddings::clase(Path::new(&m.ruta))) {
                (Tipo::Texto, embeddings::Clase::Otra) if ver && klab_core::modelos::mmproj_de(Path::new(&m.ruta)).is_none() => Some(NO_VE.into()),
                (Tipo::Embeddings, embeddings::Clase::Embeddings) | (Tipo::Texto | Tipo::Decidir, embeddings::Clase::Otra) => None,
                (Tipo::Embeddings, embeddings::Clase::Reordenador) => Some("reordena lo ya encontrado, no busca".into()),
                _ => return None,
            };
            Some(Modelo { clave: format!("gguf:{r}"), nombre: m.nombre, variante: m.variante, bytes: Some(m.bytes), motivo, donde: None, va_en: Vec::new(), voces: Vec::new(), pide_idioma: false })
        }));
    if tipo == Tipo::Embeddings {
        return v;
    }
    let ven = if ver { klab_core::modelos::de_llama_swap_que_ven(&config_de_llama_swap(app)) } else { Vec::new() };
    v.extend(de_llama_swap(app).into_iter().map(|(m, _)| Modelo { clave: format!("swap:{m}"), variante: None, bytes: None, motivo: (ver && !ven.contains(&m)).then(|| NO_VE.into()), nombre: m, donde: None, va_en: Vec::new(), voces: Vec::new(), pide_idioma: false }));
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
    // Tarda unos segundos: sin tener parado lo demás.
    if orden == "sandbox_transcribir" {
        return Ok(json!(pasar::transcribir(&app, texto(a, "clave")?, texto(a, "audio")?, a["idioma"].as_str())?));
    }
    let _uno = s.archivos.lock();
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
                    let todas = c.pasadas(&p.id);
                    let ultima = todas.first().map(|x| x.cuando);
                    let mut suyas: Vec<&Pasada> = Vec::new();
                    for x in todas.iter().filter(|x| x.huella == h) {
                        // De cada modelo, la última vez.
                        if !suyas.iter().any(|y| y.modelo.clave == x.modelo.clave && y.donde == x.donde) {
                            suyas.push(x);
                        }
                    }
                    // En cuántos textos ha dicho el usuario cuáles son buenas. Las que se puntúan solas no llevan marcas.
                    let marcas = c.marcas(&p.id);
                    let valorados = (0..p.textos.len()).filter(|i| marcas.iter().any(|m| m.texto == *i && suyas.iter().any(|x| x.id == m.pasada))).count();
                    let sin_ver = ultima.zip(c.visto(&p.id)).is_some_and(|(u, v)| u > v);
                    let mut m: Vec<&str> = suyas.iter().map(|x| x.modelo.nombre.as_str()).collect();
                    m.sort_unstable();
                    m.dedup();
                    json!({ "id": p.id, "tipo": p.tipo, "nombre": p.nombre, "descripcion": p.descripcion, "prompt": p.prompt, "primero": p.textos.first().map(|t| &t.texto), "textos": p.textos.len(), "imagenes": p.imagenes(), "modelos": m, "ultima": ultima, "sin_ver": sin_ver, "valorados": valorados })
                })
                .collect();
            Ok(json!({ "pruebas": lista, "marcha": s.ver() }))
        }
        // El usuario ha abierto sus resultados.
        "sandbox_visto" => {
            let d = c.resultados.join(c.leer(texto(a, "id")?)?.id);
            if d.is_dir() {
                escribir(&d.join("visto.json"), &ahora())?;
            }
            Ok(Value::Null)
        }
        "sandbox_marcha" => Ok(json!(s.ver())),
        "sandbox_modelos" => Ok(json!(modelos(&app, args(a, "tipo")?, a["imagenes"].as_u64().unwrap_or(0) as usize, a["aumento"].as_u64().unwrap_or(0) as u32, a["idioma"].as_str(), a["clonar"] == true))),
        // Una imagen de partida, en base64. Devuelve el nombre con el que la nombra la prueba.
        "sandbox_imagen" => {
            c.estrenar()?;
            let b = base64::Engine::decode(&base64::engine::general_purpose::STANDARD, texto(a, "datos")?).context("la imagen ha llegado mal")?;
            let n = c.guardar_imagen(&b)?;
            c.nombrar(Que::Imagenes, &n, a["nombre"].as_str().unwrap_or_default())?;
            Ok(json!(n))
        }
        // Un audio para las de transcribir o la muestra de una voz, igual.
        "sandbox_audio" => {
            c.estrenar()?;
            let b = base64::Engine::decode(&base64::engine::general_purpose::STANDARD, texto(a, "datos")?).context("el audio ha llegado mal")?;
            let muestra = a["muestra"] == true;
            let n = c.guardar_audio(&b, muestra)?;
            if muestra {
                c.nombrar(Que::Voces, &n, a["nombre"].as_str().unwrap_or_default())?;
            }
            Ok(json!(n))
        }
        // Las voces o las imágenes que ya se han usado, para usarlas en otra prueba.
        "sandbox_partidas" => Ok(json!(c.partidas(args(a, "que")?)?)),
        "sandbox_partida" => {
            c.cambiar_partida(args(a, "que")?, texto(a, "archivo")?, texto(a, "nombre")?, a["guardada"] == true)?;
            Ok(Value::Null)
        }
        // La interfaz ya ha preguntado.
        "sandbox_partida_borrar" => {
            c.borrar_partida(args(a, "que")?, texto(a, "archivo")?)?;
            Ok(Value::Null)
        }
        "sandbox_prueba" => {
            let p = c.leer(texto(a, "id")?)?;
            Ok(json!({ "huella": p.huella(), "pasadas": c.pasadas(&p.id), "marcas": c.marcas(&p.id), "prueba": p }))
        }
        "sandbox_guardar" => {
            let mut p: Prueba = args(a, "prueba")?;
            (p.nombre, p.descripcion) = (p.nombre.trim().into(), p.descripcion.trim().into());
            p.comprobar()?;
            for i in p.textos.iter().flat_map(|t| &t.imagenes) {
                c.imagen(i)?;
            }
            for i in p.textos.iter().filter_map(|t| t.audio.as_deref()).chain(p.muestra.as_ref().map(|m| m.audio.as_str())) {
                c.audio(i)?;
            }
            std::fs::create_dir_all(&c.pruebas)?;
            if p.id.is_empty() {
                let base = limpio(&p.nombre);
                let libre = |i: &String| !c.pruebas.join(format!("{i}.json")).exists() && !c.resultados.join(i).exists();
                p.id = (1..).map(|n| if n == 1 { base.clone() } else { format!("{base}-{n}") }).find(libre).unwrap_or(base.clone());
            } else {
                ensure!(c.leer(&p.id)?.tipo == p.tipo, "el tipo de una prueba no se cambia");
            }
            escribir(&c.prueba(&p.id)?, &p)?;
            limpiar(&c);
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
            limpiar(&c);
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
            limpiar(&c);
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
            let hay = modelos(&app, p.tipo, p.imagenes(), p.aumento.unwrap_or(0), p.idioma.as_deref(), p.muestra.is_some());
            let mut l: Vec<(Modelo, Donde)> = Vec::new();
            for e in args::<Vec<Elegido>>(a, "modelos")? {
                let m = voz::elegido(&hay, &e.clave).with_context(|| format!("no existe el modelo {}", e.clave))?;
                if let Some(x) = &m.motivo {
                    bail!("{} no se puede usar: {x}", m.nombre);
                }
                let donde = m.donde.unwrap_or(e.donde);
                if !l.iter().any(|(x, d)| *x == m && *d == donde) {
                    l.push((m, donde));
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

/// Para el menú: la prueba en marcha y cuánto lleva, o la última si ha acabado y aún no se han abierto sus resultados.
pub fn para_el_menu(app: &App) -> Value {
    let Some(v) = app.sandbox.como_va() else { return Value::Null };
    let sin_ver = v.fin.is_some_and(|f| !v.parada && Carpetas::de(app).visto(&v.prueba).is_some_and(|x| x < f));
    match v.fin {
        None => json!({ "prueba": v.prueba, "nombre": v.nombre, "va": v.va }),
        Some(_) if sin_ver => json!({ "prueba": v.prueba, "nombre": v.nombre, "va": null }),
        Some(_) => Value::Null,
    }
}

/// Que sobre una imagen o un audio no impide guardar ni borrar.
fn limpiar(c: &Carpetas) {
    if let Err(e) = c.limpiar_partidas() {
        apunta!("Sandbox: no se han limpiado los archivos que sobran: {e:#}");
    }
}

fn id_de_pasada(m: &Modelo) -> String {
    format!("{}-{}", (ahora() * 1000.0) as u64, limpio(&m.nombre))
}

/// Una imagen de la que parte una prueba, para la web.
pub fn imagen(app: &App, nombre: &str) -> Option<Vec<u8>> {
    std::fs::read(Carpetas::de(app).imagen(nombre).ok()?).ok()
}

/// Un audio de una prueba de oír, para la web.
pub fn audio(app: &App, nombre: &str) -> Option<Vec<u8>> {
    std::fs::read(Carpetas::de(app).audio(nombre).ok()?).ok()
}

/// Una imagen, un vídeo o un audio de un resultado, para la web.
pub fn archivo(app: &App, prueba: &str, pasada: &str, nombre: &str) -> Option<Vec<u8>> {
    let tallo = [".webp", ".mp4", ".wav", ".flac"].iter().find_map(|e| nombre.strip_suffix(e))?;
    if !valido(prueba) || !valido(pasada) || !valido(tallo) {
        return None;
    }
    std::fs::read(Carpetas::de(app).resultados.join(prueba).join(pasada).join(nombre)).ok()
}

/// Si un GGUF escribe texto: los de embeddings y los que reordenan, no.
pub fn escribe_texto(f: &Path) -> bool {
    embeddings::clase(f) == embeddings::Clase::Otra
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

    /// Lo justo de un PNG para guardarlo: la cabecera con las medidas.
    fn png(ancho: u32, alto: u32) -> Vec<u8> {
        [b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR".as_slice(), &ancho.to_be_bytes(), &alto.to_be_bytes(), &[8, 2, 0, 0, 0]].concat()
    }

    #[test]
    fn las_de_edicion() {
        let caso = |i: &[&str]| json!({ "tipo": "edicion", "nombre": "a", "prompt": "{texto}", "textos": [{ "texto": "uno", "imagenes": i }] });
        let p = |v| serde_json::from_value::<Prueba>(v).unwrap();
        p(caso(&["a.png"])).comprobar().unwrap();
        assert!(p(caso(&[])).comprobar().is_err());
        // Otra imagen, u otro orden, es otra prueba.
        assert_ne!(p(caso(&["a.png", "b.png"])).huella(), p(caso(&["b.png", "a.png"])).huella());
        let mut texto = caso(&["a.png"]);
        texto["tipo"] = "texto".into();
        // Sobre imágenes, también las de texto, y entonces todas sus preguntas.
        p(texto.clone()).comprobar().unwrap();
        assert_ne!(p(texto.clone()).huella(), p(json!({ "nombre": "a", "prompt": "{texto}", "textos": [{ "texto": "uno" }] })).huella());
        texto["textos"].as_array_mut().unwrap().push(json!({ "texto": "dos" }));
        assert!(p(texto.clone()).comprobar().is_err());
        texto["tipo"] = "embeddings".into();
        assert!(p(texto).comprobar().is_err());
    }

    #[test]
    fn las_de_una_imagen() {
        let p = |tipo: &str, aumento: Value, i: &[&str], nota: &str| serde_json::from_value::<Prueba>(json!({ "tipo": tipo, "nombre": "a", "prompt": "{texto}", "aumento": aumento, "textos": [{ "texto": nota, "imagenes": i }] })).unwrap();
        p("fondo", Value::Null, &["a.png"], "").comprobar().unwrap();
        p("ampliar", 4.into(), &["a.png"], "").comprobar().unwrap();
        for (t, a, i) in [("fondo", 2.into(), &["a.png"][..]), ("ampliar", Value::Null, &["a.png"]), ("ampliar", 3.into(), &["a.png"]), ("fondo", Value::Null, &[]), ("fondo", Value::Null, &["a.png", "b.png"]), ("edicion", Value::Null, &["a.png"])] {
            assert!(p(t, a, i, "").comprobar().is_err(), "{t}");
        }
        assert_eq!(p("fondo", Value::Null, &["a.png"], "").huella(), p("fondo", Value::Null, &["a.png"], "el pelo").huella());
        assert_ne!(p("ampliar", 2.into(), &["a.png"], "").huella(), p("ampliar", 4.into(), &["a.png"], "").huella());
    }

    #[test]
    fn las_de_video() {
        let t = json!({ "ancho": 1344, "alto": 768 });
        let p = |imagen: &Value, n: &[usize]| {
            let textos: Vec<_> = n.iter().map(|n| json!({ "texto": "x", "imagenes": vec!["a.png"; *n] })).collect();
            serde_json::from_value::<Prueba>(json!({ "tipo": "video", "nombre": "a", "prompt": "{texto}", "segundos": 5, "imagen": imagen, "textos": textos })).unwrap()
        };
        p(&t, &[0, 0]).comprobar().unwrap();
        p(&Value::Null, &[2, 2]).comprobar().unwrap();
        assert!(p(&Value::Null, &[0]).comprobar().is_err() && p(&t, &[1]).comprobar().is_err() && p(&Value::Null, &[1, 2]).comprobar().is_err());
        let mut q = p(&t, &[0, 0]);
        q.segundos = Some(3);
        assert_ne!(q.huella(), p(&t, &[0, 0]).huella());
    }

    #[test]
    fn las_de_embeddings() {
        let p = |buenos: &[usize]| serde_json::from_value::<Prueba>(json!({ "tipo": "embeddings", "nombre": "a", "prompt": "{texto}", "documentos": ["uno", "dos"], "textos": [{ "texto": "x", "buenos": buenos }] })).unwrap();
        p(&[1]).comprobar().unwrap();
        assert!(p(&[]).comprobar().is_err() && p(&[2]).comprobar().is_err());
        // Corregir cuál es el bueno no cambia lo que hace el modelo; un documento distinto, sí.
        assert_eq!(p(&[0]).huella(), p(&[1]).huella());
        let mut q = p(&[1]);
        q.documentos[0] = "tres".into();
        assert_ne!(q.huella(), p(&[1]).huella());
    }

    #[test]
    fn las_de_voz() {
        let p = |tipo: &str, t: Value| serde_json::from_value::<Prueba>(json!({ "tipo": tipo, "nombre": "a", "prompt": "{texto}", "idioma": "es", "textos": [t] })).unwrap();
        let oir = |x: &str, a: &str| p("oir", json!({ "texto": x, "audio": a }));
        p("hablar", json!({ "texto": "hola" })).comprobar().unwrap();
        oir("hola", "a.wav").comprobar().unwrap();
        assert!(p("oir", json!({ "texto": "hola" })).comprobar().is_err() && p("hablar", json!({ "texto": "hola", "audio": "a.wav" })).comprobar().is_err() && p("texto", json!({ "texto": "hola" })).comprobar().is_err());
        // Corregir lo que dice el audio solo cambia la nota.
        assert_eq!(oir("hola", "a.wav").huella(), oir("ola", "a.wav").huella());
        assert_ne!(oir("hola", "a.wav").huella(), oir("hola", "b.wav").huella());
        let mut q = p("hablar", json!({ "texto": "hola" }));
        q.muestra = Some(Muestra { audio: "a.wav".into(), texto: String::new() });
        assert_ne!(q.huella(), p("hablar", json!({ "texto": "hola" })).huella());
        (q.idioma, q.muestra) = (None, None);
        assert_ne!(q.huella(), p("hablar", json!({ "texto": "hola" })).huella());
    }

    #[test]
    fn las_de_musica() {
        let p = |s: Value, letra: &str| serde_json::from_value::<Prueba>(json!({ "tipo": "musica", "nombre": "a", "prompt": "{texto}", "segundos": s, "textos": [{ "texto": "rock", "letra": letra }] })).unwrap();
        p(json!(30), "").comprobar().unwrap();
        assert!(p(Value::Null, "").comprobar().is_err() && p(json!(600), "").comprobar().is_err());
        assert_ne!(p(json!(30), "").huella(), p(json!(30), "la la").huella());
        let mut q = p(json!(30), "la la");
        (q.tipo, q.segundos) = (Tipo::Hablar, None);
        assert!(q.comprobar().is_err());
    }

    #[test]
    fn guarda_y_limpia_lo_de_partida() {
        let t = tempfile::tempdir().unwrap();
        let d = |n: &str| t.path().join(n);
        let c = Carpetas { pruebas: d("Pruebas"), resultados: d("Resultados"), flujos: d("Flujos"), imagenes: d(r"Pruebas\Imagenes"), audios: d(r"Pruebas\Audios"), candidatos: d("Candidatos") };
        assert_eq!(medidas_png(&png(640, 480)), Some((640, 480)));
        assert!(c.guardar_imagen(b"GIF89a").is_err() && c.guardar_imagen(&png(100, 480)).is_err());
        let l: Vec<String> = [300, 400, 500, 600].iter().map(|x| c.guardar_imagen(&png(*x, 512)).unwrap()).collect();
        assert_eq!(c.guardar_imagen(&png(300, 512)).unwrap(), l[0]);
        assert!(c.imagen(&l[0]).is_ok() && c.imagen(r"..\x.png").is_err());
        let caso = |i: &String| json!({ "nombre": "a", "prompt": "{texto}", "textos": [{ "texto": "x", "imagenes": [i] }] });
        escribir(&c.pruebas.join("a.json"), &caso(&l[0])).unwrap();
        // La de un resultado de cuando la prueba era otra también hace falta.
        std::fs::create_dir_all(c.resultados.join("a")).unwrap();
        escribir(&c.resultados.join(r"a\1.json"), &json!({ "prueba": caso(&l[1]) })).unwrap();
        escribir(&c.resultados.join(r"a\marcas.json"), &json!([])).unwrap();
        assert_eq!(c.visto("a"), None);
        escribir(&c.resultados.join(r"a\visto.json"), &12.5).unwrap();
        assert_eq!(c.visto("a"), Some(12.5));
        let ayer = std::time::SystemTime::now() - std::time::Duration::from_secs(90_000);
        l[..3].iter().for_each(|i| std::fs::File::options().write(true).open(c.imagenes.join(i)).unwrap().set_modified(ayer).unwrap());
        let a: Vec<String> = [0.3, 0.5].iter().map(|f| c.guardar_audio(&voz::tests::wav(16_000, 1.0, *f), false).unwrap()).collect();
        let m = c.guardar_audio(&voz::tests::wav(44_100, 4.0, 0.5), true).unwrap();
        escribir(&c.pruebas.join("c.json"), &json!({ "textos": [{ "texto": "x" }], "nombre": "C", "muestra": { "audio": m } })).unwrap();
        std::fs::File::options().write(true).open(c.audios.join(&m)).unwrap().set_modified(ayer).unwrap();
        assert!(c.guardar_audio(b"RIFF", false).is_err() && c.audio(r"..\x.wav").is_err());
        escribir(&c.pruebas.join("b.json"), &json!({ "textos": [{ "texto": "x", "audio": a[0] }] })).unwrap();
        a.iter().for_each(|i| std::fs::File::options().write(true).open(c.audios.join(i)).unwrap().set_modified(ayer).unwrap());
        c.limpiar_partidas().unwrap();
        assert!(c.audio(&m).is_ok() && c.audio(&a[0]).is_ok() && c.audio(&a[1]).is_err());
        assert_eq!(l.iter().map(|i| c.imagen(i).is_ok()).collect::<Vec<_>>(), [true, true, false, true]);
        // Las que se pueden volver a usar: solo las voces, con su nombre y lo que dicen.
        c.nombrar(Que::Voces, &m, "Ana").unwrap();
        c.nombrar(Que::Voces, &m, "Otra").unwrap();
        let v = c.partidas(Que::Voces).unwrap();
        assert_eq!((v.len(), &v[0]["archivo"], &v[0]["nombre"], v[0]["usan"].as_array().unwrap().len()), (1, &json!(m), &json!("Ana"), 1));
        assert_eq!(c.partidas(Que::Imagenes).unwrap().len(), 3);
        // Guardada, se queda aunque no la use nadie; si se deja de guardar, se va, y su nombre con ella.
        std::fs::remove_file(c.pruebas.join("c.json")).unwrap();
        c.cambiar_partida(Que::Voces, &m, "Ana", true).unwrap();
        // La que usa una prueba, o un resultado, no se puede borrar; las demás, sí, con su nombre.
        assert!([&l[0], &l[1]].iter().all(|i| c.borrar_partida(Que::Imagenes, i).is_err()));
        c.nombrar(Que::Imagenes, &l[3], "Foto").unwrap();
        c.borrar_partida(Que::Imagenes, &l[3]).unwrap();
        assert!(c.imagen(&l[3]).is_err() && std::fs::read_to_string(c.imagenes.join("nombres.json")).unwrap().trim() == "{}");
        c.limpiar_partidas().unwrap();
        assert!(c.audio(&m).is_ok() && c.cambiar_partida(Que::Voces, r"..\x.wav", "x", true).is_err());
        c.cambiar_partida(Que::Voces, &m, "Ana", false).unwrap();
        c.limpiar_partidas().unwrap();
        assert!(c.audio(&m).is_err() && std::fs::read_to_string(c.audios.join("nombres.json")).unwrap().trim() == "{}");
        // Sin entender los nombres no se borra nada.
        std::fs::write(c.audios.join("nombres.json"), "{").unwrap();
        assert!(c.limpiar_partidas().is_err());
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
