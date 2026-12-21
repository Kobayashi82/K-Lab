//! Un manifiesto por programa (`programas\<id>.toml`): dónde está, cómo se arranca, se cierra y se actualiza, cómo se
//! sabe si está encendido, su web y su recurso de GPU. Para añadir un programa se escribe un manifiesto, no código.

use std::path::Path;

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

use crate::rutas::Raiz;

/// Las categorías, en el orden en que se enseñan. Las de programas son las carpetas de `E:\K-Lab`; «Motores» es lo que
/// carga los modelos para los demás (llama.cpp, Strata, Bonsai y Llama-Swap); va
/// con el sistema.
pub const CATEGORIAS: &[&str] = &["Audio", "Imagen", "Texto", "Voz", "Motores"];

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Programa {
    /// El nombre del archivo, sin `.toml`.
    #[serde(default)]
    pub id: String,
    pub nombre: String,
    pub categoria: String,
    /// Propio (del usuario) o de terceros.
    #[serde(default)]
    pub propio: bool,
    #[serde(default)]
    pub descripcion: String,
    /// La carpeta del programa (`{raiz}\...`, o la de `ProjectAI` mientras no se traslade).
    pub carpeta: String,
    /// Su web, si tiene (en este PC: `http://127.0.0.1:<puerto>`).
    #[serde(default)]
    pub web: Option<String>,
    /// Su imagen: un `.png`, `.jpg`, `.svg` o `.ico`, relativo a su carpeta. Si no se dice, se usa el icono de su
    /// carpeta (`desktop.ini`); la que se elige en K-Lab manda sobre las dos.
    #[serde(default)]
    pub icono: Option<String>,
    /// Carpetas suyas que se abren a menudo (salida, entrada...).
    #[serde(default)]
    pub carpetas: Vec<Carpeta>,
    /// Los registros que escribe él mismo: K-Lab los enseña en vivo, lo haya arrancado quien sea.
    #[serde(default)]
    pub registros: Vec<Carpeta>,
    /// De dónde sale su versión.
    #[serde(default)]
    pub version: Option<Version>,
    /// Sus entornos de Python, relativos a su carpeta. Un tramo puede ser `*` (`runtime\*\venv`).
    #[serde(default)]
    pub python: Vec<String>,
    /// Los modelos que usa: carpetas o archivos enteros, o un repo de la caché de Hugging Face (`autor/modelo`).
    #[serde(default)]
    pub modelos: Vec<String>,
    /// Archivos suyos que nombran modelos: usa los que salgan en una línea que no sea un comentario.
    #[serde(default)]
    pub modelos_en: Vec<String>,
    /// Partes suyas que se cuentan aparte al medir el disco (salida, cachés...). Los entornos y `.git` ya se separan.
    #[serde(default)]
    pub disco: Vec<Carpeta>,
    /// Los archivos de configuración que se ven y se editan en la ficha.
    #[serde(default)]
    pub configuracion: Vec<Carpeta>,
    /// Dónde se mira si hay una versión nueva.
    #[serde(default)]
    pub novedades: Option<Novedades>,
    /// La carpeta de sus nodos (ComfyUI), que se actualizan por separado.
    #[serde(default)]
    pub nodos: Option<String>,
    /// Si sus paquetes de Python se pueden subir de uno en uno. Si no, los elige el programa al actualizarse.
    #[serde(default)]
    pub paquetes_sueltos: bool,
    /// Los paquetes que no se tocan al actualizar otros: torch y los que van a juego con él.
    #[serde(default)]
    pub fijados: Vec<String>,
    /// Sus `requirements.txt`: cuentan para saber qué paquetes están retenidos.
    #[serde(default)]
    pub requisitos: Vec<String>,
    /// Paquetes que piden sus `requirements.txt` o los de sus nodos y que no hacen falta: no se avisa si no están.
    #[serde(default)]
    pub opcionales: Vec<String>,
    /// Los ajustes importantes, para cambiarlos con un formulario.
    #[serde(default)]
    pub ajustes: Vec<Ajuste>,
    /// Si es el motor de los modelos de lenguaje: los programas le hablan a través de K-Lab.
    #[serde(default)]
    pub pasarela: Option<Pasarela>,
    /// Si es un motor de voz: le llega su parte de `/v1/audio/` por el puerto de la pasarela.
    #[serde(default)]
    pub voz: Option<Voz>,
    /// Sus recursos en los turnos de la gráfica.
    #[serde(default)]
    pub gpu: Vec<String>,
    /// El recurso que se descarga para que deje libre la gráfica sin cerrarlo. Sin él, hay que cerrarlo.
    #[serde(default)]
    pub suelta: Option<String>,
    /// Las formas de arrancarlo; la primera es la normal.
    #[serde(default)]
    pub arrancar: Vec<Accion>,
    #[serde(default)]
    pub cerrar: Option<Accion>,
    #[serde(default)]
    pub actualizar: Option<Accion>,
    /// Con qué se prueba que su modelo funciona, al cambiarlo por uno nuevo: acaba en 0 si va bien.
    #[serde(default)]
    pub comprobar: Option<Orden>,
    #[serde(default)]
    pub estado: Sondas,
    /// Notas para quien lo lea (no se usan).
    #[serde(default)]
    pub notas: Vec<String>,
}

/// K-Lab escucha en `puerto` con la API de OpenAI y se lo pasa al motor.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Pasarela {
    /// Donde llaman los programas.
    pub puerto: u16,
    /// Donde escucha el motor, en este PC.
    pub motor: u16,
    /// Qué recurso de la gráfica usa cada modelo: el primero que coincida. Sin ninguno, no se pide turno.
    #[serde(default)]
    pub turnos: Vec<TurnoDe>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Voz {
    pub hace: HaceVoz,
    /// Donde escucha, en este PC.
    pub motor: u16,
    /// Su recurso en los turnos de la gráfica. Sin él (va en la CPU), no se pide turno.
    #[serde(default)]
    pub recurso: Option<String>,
    /// El que atiende cuando la petición no dice cuál (`model` = el id de su programa).
    #[serde(default)]
    pub normal: bool,
    /// Las voces que tiene, para compararlas en el Sandbox.
    #[serde(default)]
    pub voces: Voces,
    /// Los idiomas que sabe (es, en...). Sin ellos, no se sabe.
    #[serde(default)]
    pub idiomas: Vec<String>,
    /// Si puede hablar con la voz de una muestra.
    #[serde(default)]
    pub clona: bool,
    /// Si hay que decirle el idioma, porque no lo reconoce.
    #[serde(default)]
    pub pide_idioma: bool,
    /// La VRAM que ocupa, para pedirla en una prueba del Sandbox.
    #[serde(default)]
    pub mib: Option<u32>,
}

/// Las voces de un motor: una lista, si valen para todos sus idiomas, o las de cada idioma.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Voces {
    Todas(Vec<String>),
    PorIdioma(std::collections::BTreeMap<String, Vec<String>>),
}

impl Default for Voces {
    fn default() -> Self {
        Voces::Todas(Vec::new())
    }
}

impl Voces {
    /// Las que hablan un idioma; sin él, todas.
    pub fn de(&self, idioma: Option<&str>) -> Vec<String> {
        match (self, idioma) {
            (Voces::Todas(l), _) => l.clone(),
            (Voces::PorIdioma(m), Some(i)) => m.get(i).cloned().unwrap_or_default(),
            (Voces::PorIdioma(m), None) => m.values().flatten().cloned().collect(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum HaceVoz {
    /// Texto a voz.
    Hablar,
    /// Voz a texto.
    Oir,
    /// Un estilo y una letra, a canción. Solo en el Sandbox.
    Componer,
    /// Un documento y unas preguntas cerradas, a la respuesta de cada una con su probabilidad. Solo en el Sandbox.
    Decidir,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TurnoDe {
    /// Lo que lleva el nombre del modelo; vacío, cualquiera.
    #[serde(default)]
    pub modelo: String,
    /// Sin él, ese modelo va sin turno.
    #[serde(default)]
    pub recurso: Option<String>,
    /// Va en la CPU: ni pide turno ni cuenta como algo cargado en la gráfica.
    #[serde(default)]
    pub cpu: bool,
}

impl Pasarela {
    fn turno(&self, modelo: &str) -> Option<&TurnoDe> {
        let m = modelo.to_lowercase();
        if m.is_empty() {
            return None;
        }
        self.turnos.iter().find(|t| m.contains(&t.modelo.to_lowercase()))
    }

    pub fn recurso(&self, modelo: &str) -> Option<&str> {
        self.turno(modelo)?.recurso.as_deref()
    }

    pub fn en_cpu(&self, modelo: &str) -> bool {
        self.turno(modelo).is_some_and(|t| t.cpu)
    }
}

/// De dónde salen las versiones nuevas. `calma`: los días que puede llevar esperando una antes de avisar (para los que
/// publican a diario); en la ficha se ve siempre.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "tipo", rename_all = "lowercase", deny_unknown_fields)]
pub enum Novedades {
    /// La última release de GitHub que tenga todos los `archivos` (expresiones regulares; su tamaño es la descarga).
    Github {
        repo: String,
        #[serde(default)]
        archivos: Vec<String>,
        /// También las marcadas como «pre-release».
        #[serde(default)]
        previas: bool,
        #[serde(default)]
        calma: u32,
    },
    /// Los commits que le faltan a su repo de git (el de `version`), si su origen es GitHub.
    Commits {
        #[serde(default)]
        calma: u32,
    },
    /// Un paquete de PyPI; `repo`, para las notas de cada versión.
    Pypi {
        paquete: String,
        #[serde(default)]
        repo: Option<String>,
    },
    /// Una versión escrita en un archivo de internet (el grupo de `patron`), que es una release de `repo`.
    Texto {
        url: String,
        patron: String,
        repo: String,
        #[serde(default)]
        archivos: Vec<String>,
    },
    /// Lo que dice el actualizador de Strata.
    Strata,
}

/// Un ajuste de una de sus configuraciones: el trozo que encaja en el grupo de `patron`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Ajuste {
    /// La `ruta` de la configuración donde está.
    pub en: String,
    pub titulo: String,
    #[serde(default)]
    pub ayuda: String,
    /// Expresión regular con un grupo: el valor. Si encaja varias veces, se cambian todas.
    pub patron: String,
    #[serde(flatten)]
    pub tipo: TipoAjuste,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "tipo", rename_all = "lowercase")]
pub enum TipoAjuste {
    /// Un interruptor; `si` y `no`: cómo se escriben en el archivo.
    Si {
        #[serde(default = "verdadero")]
        si: String,
        #[serde(default = "falso")]
        no: String,
    },
    Numero {
        minimo: i64,
        maximo: i64,
        #[serde(default)]
        unidad: String,
    },
    Opciones { opciones: Vec<Opcion> },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Opcion {
    pub valor: String,
    pub texto: String,
}

fn verdadero() -> String {
    "true".into()
}

fn falso() -> String {
    "false".into()
}

/// Cómo se sabe la versión instalada.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "tipo", rename_all = "lowercase", deny_unknown_fields)]
pub enum Version {
    /// Un repo de git: la etiqueta más cercana, el commit y su fecha.
    Git {
        #[serde(default)]
        ruta: String,
    },
    /// Lo que dice el ejecutable con `--version`; `patron` es una expresión regular y su primer grupo, la versión.
    Exe { ruta: String, patron: String },
    /// Un paquete de su entorno de Python.
    Paquete { nombre: String },
    /// El nombre de la carpeta a la que apunta un junction (`terminal\current` → `0.1.78`).
    /// Con `activo`, un JSON con su `version`: si existe, manda (Strata deja ahí la versión que se puso al actualizar).
    Enlace { ruta: String, activo: Option<String> },
}

/// Una carpeta con nombre: relativa a la del programa, o con `{raiz}` o `%VARIABLES%`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Carpeta {
    pub nombre: String,
    pub ruta: String,
}

/// Algo que K-Lab sabe ejecutar de un programa: una orden (`consola`) o un lanzador suyo (`.ps1`, `.bat`, `.exe`,
/// `.vbs`), relativo a su carpeta. Tiene que estar uno de los dos.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Accion {
    #[serde(default)]
    pub nombre: Option<String>,
    #[serde(default)]
    pub lanzador: String,
    #[serde(default)]
    pub argumentos: Vec<String>,
    /// El programa y sus argumentos. K-Lab lo lanza él mismo, sin ventana, y guarda su salida para enseñarla.
    #[serde(default)]
    pub consola: Option<Orden>,
    /// Al actualizar: se puede con el programa en marcha (su actualizador ya para lo que haga falta).
    #[serde(default)]
    pub en_marcha: bool,
    /// Al actualizar: lo que se copia antes para poder volver (archivos, carpetas o `*.dll`), además del commit y de las
    /// versiones de los paquetes, que se apuntan siempre.
    #[serde(default)]
    pub copia: Vec<String>,
    /// Al actualizar: lo que conviene saber antes.
    #[serde(default)]
    pub aviso: String,
}

/// Un programa con sus argumentos.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Orden {
    /// Relativo a la carpeta del programa: un `.exe`, o un `.bat`, `.cmd` o `.ps1` (que se ejecutan con su intérprete).
    pub ejecutar: String,
    #[serde(default)]
    pub argumentos: Vec<String>,
    /// Dónde se ejecuta, relativa a la del programa. Sin ella, la del programa.
    #[serde(default)]
    pub carpeta: Option<String>,
    /// Variables de entorno que necesita.
    #[serde(default)]
    pub entorno: std::collections::BTreeMap<String, String>,
}

/// Cómo se sabe si está encendido: un puerto que responde o un proceso que coincide.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Sondas {
    #[serde(default)]
    pub puertos: Vec<u16>,
    #[serde(default)]
    pub procesos: Vec<Proceso>,
}

/// Coincide si el ejecutable se llama `exe` y su línea de órdenes contiene `contiene` (los dos opcionales, sin
/// distinguir mayúsculas; `contiene` admite `{raiz}`, `{carpeta}` y `%VARIABLES%`).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Proceso {
    #[serde(default)]
    pub exe: Option<String>,
    #[serde(default)]
    pub contiene: Option<String>,
}

impl Programa {
    pub fn carpeta(&self, r: &Raiz) -> std::path::PathBuf {
        r.ruta(&self.carpeta)
    }

    /// Una de sus carpetas con nombre, ya resuelta.
    pub fn carpeta_extra(&self, r: &Raiz, c: &Carpeta) -> std::path::PathBuf {
        self.carpeta(r).join(r.expandir(&c.ruta))
    }

    /// Lo que no cuadra del manifiesto con lo que hay en el disco: no impide usarlo, pero se enseña.
    pub fn avisos(&self, r: &Raiz) -> Vec<String> {
        let mut v = Vec::new();
        if !CATEGORIAS.contains(&self.categoria.as_str()) {
            v.push(format!("categoría desconocida: {}", self.categoria));
        }
        let carpeta = self.carpeta(r);
        if !carpeta.is_dir() {
            v.push(format!("no existe la carpeta {}", carpeta.display()));
            return v;
        }
        let acciones = self.arrancar.iter().chain(&self.cerrar).chain(&self.actualizar);
        for a in acciones {
            if a.lanzador.is_empty() {
                if a.consola.is_none() {
                    v.push("una acción no dice qué ejecutar".into());
                }
            } else if !carpeta.join(&a.lanzador).is_file() {
                v.push(format!("no existe el lanzador {}", a.lanzador));
            }
            if let Some(o) = &a.consola {
                if !carpeta.join(&o.ejecutar).is_file() {
                    v.push(format!("no existe {}", o.ejecutar));
                }
                if let Some(c) = &o.carpeta
                    && !carpeta.join(c).is_dir()
                {
                    v.push(format!("no existe la carpeta {c} (donde se ejecuta {})", o.ejecutar));
                }
            }
        }
        for c in &self.carpetas {
            if !self.carpeta_extra(r, c).is_dir() {
                v.push(format!("no existe la carpeta «{}» ({})", c.nombre, c.ruta));
            }
        }
        for c in &self.configuracion {
            if !self.carpeta_extra(r, c).is_file() {
                v.push(format!("no existe la configuración «{}» ({})", c.nombre, c.ruta));
            }
        }
        for p in &self.python {
            if crate::rutas::con_comodin(&carpeta.join(r.expandir(p))).is_empty() {
                v.push(format!("no existe el entorno de Python {p}"));
            }
        }
        if let Some(i) = &self.icono
            && !carpeta.join(i).is_file()
        {
            v.push(format!("no existe la imagen {i}"));
        }
        if self.estado.puertos.is_empty() && self.estado.procesos.is_empty() {
            v.push("sin puertos ni procesos: no se puede saber si está encendido".into());
        }
        for p in &self.estado.procesos {
            if p.exe.is_none() && p.contiene.is_none() {
                v.push("un proceso sin «exe» ni «contiene» coincide con todo".into());
            }
        }
        v
    }
}

pub fn leer(ruta: &Path) -> Result<Programa> {
    let texto = std::fs::read_to_string(ruta).with_context(|| format!("no se puede leer {}", ruta.display()))?;
    let mut p: Programa = toml::from_str(&texto).with_context(|| format!("{} no es un manifiesto válido", ruta.display()))?;
    p.id = ruta.file_stem().unwrap_or_default().to_string_lossy().into_owned();
    Ok(p)
}

/// Todos los manifiestos de `programas`, por categoría y nombre. Los que no se pueden leer van a la lista de errores.
pub fn cargar(r: &Raiz) -> (Vec<Programa>, Vec<String>) {
    let (mut ok, mut errores) = (Vec::new(), Vec::new());
    let dir = r.repo.join("programas");
    match std::fs::read_dir(&dir) {
        Ok(it) => {
            for e in it.flatten() {
                let ruta = e.path();
                if ruta.extension().is_some_and(|x| x == "toml") {
                    match leer(&ruta) {
                        Ok(p) => ok.push(p),
                        Err(e) => errores.push(format!("{e:#}")),
                    }
                }
            }
        }
        Err(e) => errores.push(format!("no se puede leer {}: {e}", dir.display())),
    }
    let orden = |c: &str| CATEGORIAS.iter().position(|x| *x == c).unwrap_or(CATEGORIAS.len());
    ok.sort_by(|a, b| orden(&a.categoria).cmp(&orden(&b.categoria)).then_with(|| a.nombre.to_lowercase().cmp(&b.nombre.to_lowercase())));
    (ok, errores)
}

#[cfg(test)]
mod tests {
    use super::*;

    const EJEMPLO: &str = r#"
nombre = "ACE Music"
categoria = "Audio"
carpeta = '{raiz}\Audio\ACE Music'
web = "http://127.0.0.1:23765"
gpu = ["acemusic"]

[[arrancar]]
lanzador = "ACE Music - Start.vbs"
argumentos = ["/noweb"]

[cerrar]
lanzador = "ACE Music - Close.vbs"

[estado]
puertos = [23766, 23765]
procesos = [{ exe = "acemusic.exe" }]
"#;

    #[test]
    fn lee_un_manifiesto() {
        let p: Programa = toml::from_str(EJEMPLO).unwrap();
        assert_eq!(p.nombre, "ACE Music");
        assert!(!p.propio);
        assert_eq!(p.arrancar[0].argumentos, ["/noweb"]);
        assert_eq!(p.estado.puertos, [23766, 23765]);
        assert_eq!(p.estado.procesos[0].exe.as_deref(), Some("acemusic.exe"));
    }

    #[test]
    fn un_campo_mal_escrito_es_un_error() {
        assert!(toml::from_str::<Programa>(&EJEMPLO.replace("gpu =", "gpus =")).is_err());
    }

    #[test]
    fn los_manifiestos_del_repo_son_validos() {
        let repo = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap().to_path_buf();
        let r = Raiz::de_repo(repo).unwrap();
        let (programas, errores) = cargar(&r);
        assert!(errores.is_empty(), "{errores:#?}");
        assert!(!programas.is_empty());
        for p in &programas {
            assert!(CATEGORIAS.contains(&p.categoria.as_str()), "{}: {}", p.id, p.categoria);
        }
    }
}
