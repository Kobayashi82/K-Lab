//! Los modelos que hay en el disco (`Modelos`, la caché de Hugging Face y lo que los programas guardan en su carpeta),
//! qué ocupan, su variante y qué programas los usan según sus manifiestos.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use regex::Regex;
use serde::Serialize;

use crate::disco::recorrer;
use crate::manifiesto::Programa;
use crate::rutas::Raiz;

const PESOS: &[&str] = &["gguf", "safetensors", "onnx", "pt", "pth", "ckpt", "bin"];
/// Por debajo no es un modelo, sino un archivo auxiliar.
const MINIMO: u64 = 5 * 1024 * 1024;

#[derive(Debug, Clone, Serialize)]
pub struct Modelo {
    /// `Texto`, `Audio`... la carpeta dentro de `Modelos`; `Hugging Face` (la caché) o el programa que lo guarda.
    pub grupo: String,
    /// La carpeta, dentro del grupo.
    pub carpeta: String,
    pub nombre: String,
    pub ruta: String,
    pub bytes: u64,
    /// Los trozos en que está partido.
    pub partes: usize,
    pub formato: String,
    /// La cuantización o el tipo, según su nombre: `Q4_K_M`, `int8`...
    pub variante: Option<String>,
    /// Los id de los programas que lo usan.
    pub usan: Vec<String>,
}

static TROZO: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^(.*)-\d{5}-of-\d{5,6}$").unwrap());
static VARIANTE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)(?:^|[-_. ])((?:UD-)?I?Q\d_(?:K_(?:XL|[SML])|K|[01])|PT?Q\d_\d|nvfp4|w4a8|int[48]|fp8|bf16|fp16|f16|fp32|f32)(?:$|[-_. a-z])").unwrap()
});

/// La variante que dice un nombre de archivo, sin su extensión.
pub fn variante(nombre: &str) -> Option<String> {
    VARIANTE.captures(nombre).map(|c| c[1].to_string())
}

/// Un repo de Hugging Face (`autor/modelo`), no una ruta.
fn es_repo(m: &str) -> bool {
    m.contains('/') && !m.contains('\\')
}

/// Las carpetas y archivos de modelos que dice el manifiesto.
pub fn rutas_de(p: &Programa, r: &Raiz) -> Vec<PathBuf> {
    p.modelos.iter().filter(|m| !es_repo(m)).map(|m| p.carpeta(r).join(r.expandir(m))).collect()
}

/// Un modelo por archivo de pesos; los trozos (`-00001-of-00004`) cuentan como uno. Devuelve también los archivos de
/// cada uno, para buscar quién los nombra.
fn en(dir: &Path, grupo: &str, base: &Path) -> Vec<(Modelo, Vec<PathBuf>)> {
    let mut hay: BTreeMap<PathBuf, (u64, Vec<PathBuf>)> = BTreeMap::new();
    recorrer(dir, &mut |f, n| {
        let ext = f.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
        if PESOS.contains(&ext.as_str()) {
            let tallo = f.file_stem().unwrap_or_default().to_string_lossy().into_owned();
            let tallo = TROZO.captures(&tallo).map_or_else(|| tallo.clone(), |c| c[1].to_string());
            let x = hay.entry(f.with_file_name(format!("{tallo}.{ext}"))).or_default();
            x.0 += n;
            x.1.push(f.to_path_buf());
        }
    });
    hay.retain(|_, (n, _)| *n >= MINIMO);
    hay.into_iter()
        .map(|(clave, (bytes, mut archivos))| {
            archivos.sort();
            let nombre = clave.file_stem().unwrap_or_default().to_string_lossy().into_owned();
            let carpeta = clave.parent().and_then(|p| p.strip_prefix(base).ok()).map(|p| p.display().to_string()).unwrap_or_default();
            // `model.safetensors` no dice nada: la variante puede estar en el nombre de su carpeta (`lm-int8`).
            let v = variante(&nombre).or_else(|| variante(Path::new(&carpeta).file_name()?.to_str()?));
            let formato = clave.extension().unwrap_or_default().to_string_lossy().into_owned();
            let ruta = archivos[0].display().to_string();
            (Modelo { grupo: grupo.into(), carpeta, nombre, ruta, bytes, partes: archivos.len(), formato, variante: v, usan: vec![] }, archivos)
        })
        .collect()
}

/// La caché de Hugging Face: un modelo por repo (`models--autor--nombre`). Los que no tienen nada dentro no salen.
fn cache(hub: &Path) -> Vec<Modelo> {
    let mut v = Vec::new();
    for e in std::fs::read_dir(hub).into_iter().flatten().flatten() {
        let n = e.file_name().to_string_lossy().into_owned();
        let Some((autor, nombre)) = n.strip_prefix("models--").and_then(|x| x.split_once("--")) else { continue };
        let mut bytes = 0;
        recorrer(&e.path(), &mut |_, n| bytes += n);
        if bytes >= 64 * 1024 {
            v.push(Modelo {
                grupo: "Hugging Face".into(),
                carpeta: autor.into(),
                nombre: nombre.into(),
                ruta: e.path().display().to_string(),
                bytes,
                partes: 1,
                formato: "caché".into(),
                variante: variante(nombre),
                usan: vec![],
            });
        }
    }
    v.sort_by_key(|m| (m.carpeta.to_lowercase(), m.nombre.to_lowercase()));
    v
}

/// Un archivo sin sus comentarios (líneas que empiezan por `#`, `;` o `//`), en minúsculas.
fn sin_comentarios(t: &str) -> String {
    t.lines().filter(|l| !["#", ";", "//"].iter().any(|c| l.trim_start().starts_with(c))).collect::<Vec<_>>().join("\n").to_lowercase()
}

/// Los archivos que son un modelo de la lista: todos sus trozos y lo que va con su nombre (su ficha, su imagen). De uno de la caché
/// de Hugging Face, su carpeta.
pub fn archivos_de(ruta: &Path) -> Vec<PathBuf> {
    if ruta.is_dir() {
        return vec![ruta.into()];
    }
    let parte = |p: &Path| (p.file_stem().unwrap_or_default().to_string_lossy().into_owned(), p.extension().unwrap_or_default().to_string_lossy().to_lowercase());
    let (tallo, ext) = parte(ruta);
    let base = TROZO.captures(&tallo).map(|c| c[1].to_string());
    let suyo = |p: &Path| {
        let (t, e) = parte(p);
        if p == ruta || base.is_some() && e == ext && TROZO.captures(&t).map(|c| c[1].to_string()) == base {
            return true;
        }
        let n = p.file_name().unwrap_or_default().to_string_lossy().into_owned();
        !PESOS.contains(&e.as_str()) && n.starts_with(&format!("{}.", base.as_ref().unwrap_or(&tallo)))
    };
    let mut v: Vec<PathBuf> = std::fs::read_dir(ruta.parent().unwrap_or(ruta)).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.is_file() && suyo(p)).collect();
    v.sort();
    v
}

/// Los modelos que sirve Llama-Swap según su `config.yaml`, y si cada uno tiene su variante sin pensar (`:nothink`).
pub fn de_llama_swap(config: &str) -> Vec<(String, bool)> {
    let Ok(v) = serde_yaml_ng::from_str::<serde_yaml_ng::Value>(config) else { return vec![] };
    let Some(m) = v.get("models").and_then(|m| m.as_mapping()) else { return vec![] };
    m.iter()
        .filter_map(|(k, x)| {
            let nothink = x.get("filters").and_then(|f| f.get("setParamsByID")).and_then(|s| s.as_mapping()).is_some_and(|s| s.keys().any(|k| k.as_str().is_some_and(|k| k.ends_with(":nothink"))));
            Some((k.as_str()?.to_string(), nothink))
        })
        .collect()
}

/// Los de Llama-Swap que ven imágenes: los que cargan su `--mmproj`.
pub fn de_llama_swap_que_ven(config: &str) -> Vec<String> {
    let Ok(v) = serde_yaml_ng::from_str::<serde_yaml_ng::Value>(config) else { return vec![] };
    let Some(m) = v.get("models").and_then(|m| m.as_mapping()) else { return vec![] };
    m.iter().filter(|(_, x)| x.get("cmd").and_then(|c| c.as_str()).is_some_and(|c| c.contains("--mmproj"))).filter_map(|(k, _)| k.as_str().map(str::to_string)).collect()
}

/// Con qué ve imágenes un GGUF: el `mmproj` de su carpeta que más se parece en el nombre.
pub fn mmproj_de(gguf: &Path) -> Option<PathBuf> {
    let limpio = |p: &Path| p.file_stem().unwrap_or_default().to_string_lossy().to_lowercase();
    // Por palabras: por letras, un guion de más haría ganar a otro.
    let partes = |s: &str| s.split(['-', '.', '_', ' ']).filter(|x| !x.is_empty()).map(str::to_string).collect::<Vec<_>>();
    let suyo = partes(&limpio(gguf));
    let mut v: Vec<(usize, usize, PathBuf)> = std::fs::read_dir(gguf.parent()?)
        .ok()?
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("gguf")))
        .filter_map(|p| {
            let n = limpio(&p);
            // Lo que dice de qué modelo es va antes o, si empieza por él, después.
            let de = partes(n.strip_prefix("mmproj").unwrap_or(n.split_once("mmproj")?.0));
            let comun = suyo.iter().zip(&de).take_while(|(a, b)| a == b).count();
            Some((comun, de.len() - comun, p))
        })
        .collect();
    // El que más coincide y, a igualdad, al que menos le sobra: el de la versión normal, y no el de una variante.
    v.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)).then(a.2.cmp(&b.2)));
    v.into_iter().next().map(|x| x.2)
}

pub fn todos(programas: &[Programa], r: &Raiz) -> Vec<Modelo> {
    let raiz = r.raiz.join("Modelos");
    let mut v = Vec::new();
    for g in ["Audio", "Imagen", "Texto", "Voz"] {
        v.extend(en(&raiz.join(g), g, &raiz.join(g)));
    }
    for p in programas {
        for d in rutas_de(p, r).into_iter().filter(|d| !d.starts_with(&raiz) && d.is_dir()) {
            v.extend(en(&d, &p.nombre, &p.carpeta(r)));
        }
    }
    let mut repos = cache(&raiz.join("HuggingFace").join("hub"));
    for p in programas {
        let rutas = rutas_de(p, r);
        let textos: Vec<String> =
            p.modelos_en.iter().filter_map(|f| std::fs::read(p.carpeta(r).join(r.expandir(f))).ok()).map(|b| sin_comentarios(&String::from_utf8_lossy(&b))).collect();
        for (m, archivos) in &mut v {
            let suyo = archivos.iter().any(|a| {
                let n = a.file_name().unwrap_or_default().to_string_lossy().to_lowercase();
                rutas.iter().any(|d| a.starts_with(d)) || textos.iter().any(|t| t.contains(&n))
            });
            if suyo {
                m.usan.push(p.id.clone());
            }
        }
        for m in &mut repos {
            if p.modelos.iter().any(|x| x.eq_ignore_ascii_case(&format!("{}/{}", m.carpeta, m.nombre))) {
                m.usan.push(p.id.clone());
            }
        }
    }
    v.into_iter().map(|(m, _)| m).chain(repos).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn variantes() {
        for (n, v) in [
            ("Qwen3.5-4B-Q4_K_M", Some("Q4_K_M")),
            ("Qwen4-35B-A3B-UD-Q4_K_XL", Some("UD-Q4_K_XL")),
            ("Ternary-Bonsai-2.5-27B-PTQ1_0-mtp", Some("PTQ1_0")),
            ("Ternary-Bonsai-2-27B-PQ2_0", Some("PQ2_0")),
            ("Hy-MT2-1.8B-Q8_0", Some("Q8_0")),
            ("krea2_turbo_int8_convrot", Some("int8")),
            ("qwen_3_8b_fp8mixed", Some("fp8")),
            ("qwen3vl_32b_minimax_h3_nvfp4_awq", Some("nvfp4")),
            ("Qwen3.5-4B-mmproj-F16", Some("F16")),
            ("lm-int8", Some("int8")),
            ("flux2-vae", None),
        ] {
            assert_eq!(variante(n).as_deref(), v, "{n}");
        }
    }

    #[test]
    fn los_de_llama_swap() {
        let c = "models:\n  a:\n    cmd: x\n    filters: &t\n      setParamsByID:\n        \"${MODEL_ID}:nothink\": { x: 1 }\n  b:\n    filters: *t\n  c:\n    cmd: y\n";
        assert_eq!(de_llama_swap(c), [("a".into(), true), ("b".into(), true), ("c".into(), false)]);
        assert!(de_llama_swap("nada").is_empty());
        assert_eq!(de_llama_swap_que_ven("models:\n  a:\n    cmd: >\n      x\n      --mmproj y\n  b:\n    cmd: x\n"), ["a"]);
    }

    #[test]
    fn que_archivos_son_un_modelo() {
        let t = tempfile::tempdir().unwrap();
        for n in ["m.gguf", "m.metadata.json", "m.preview.png", "m.safetensors", "m-2.gguf", "q-00001-of-00002.gguf", "q-00002-of-00002.gguf", "q.txt", "config.json"] {
            std::fs::write(t.path().join(n), "").unwrap();
        }
        let de = |n: &str| archivos_de(&t.path().join(n)).iter().map(|p| p.file_name().unwrap().to_string_lossy().into_owned()).collect::<Vec<_>>();
        assert_eq!(de("m.gguf"), ["m.gguf", "m.metadata.json", "m.preview.png"]);
        assert_eq!(de("q-00001-of-00002.gguf"), ["q-00001-of-00002.gguf", "q-00002-of-00002.gguf", "q.txt"]);
        assert_eq!(archivos_de(t.path()), [t.path()]);
    }

    #[test]
    fn el_mmproj_de_cada_uno() {
        let t = tempfile::tempdir().unwrap();
        let g = t.path().join("Qwen3.5-4B-Q4_K_M.gguf");
        assert_eq!(mmproj_de(&g), None);
        for n in ["Qwen3.5-4B-Q4_K_M", "Qwen3.5-4B-heretic.mmproj-f16", "Qwen3.5-4B-mmproj-F16"] {
            std::fs::write(t.path().join(format!("{n}.gguf")), "").unwrap();
        }
        let nombre = |g: &str| mmproj_de(&t.path().join(g)).unwrap().file_name().unwrap().to_string_lossy().into_owned();
        assert_eq!(nombre("Qwen3.5-4B-Q4_K_M.gguf"), "Qwen3.5-4B-mmproj-F16.gguf");
        assert_eq!(nombre("Qwen3.5-4B-heretic-Q4_K_M.gguf"), "Qwen3.5-4B-heretic.mmproj-f16.gguf");
    }

    #[test]
    fn junta_trozos_y_sabe_quien_los_usa() {
        let t = tempfile::tempdir().unwrap();
        let r = Raiz::de_repo(t.path().join("K-Lab")).unwrap();
        let mas = |f: &str, n: u64| {
            let f = t.path().join(f);
            std::fs::create_dir_all(f.parent().unwrap()).unwrap();
            std::fs::File::create(f).unwrap().set_len(n).unwrap();
        };
        mas("Modelos\\Texto\\Q\\q-00001-of-00002.gguf", MINIMO);
        mas("Modelos\\Texto\\Q\\q-00002-of-00002.gguf", 10);
        mas("Modelos\\Texto\\viejo.gguf", MINIMO);
        mas("Modelos\\Texto\\chico.gguf", 10);
        mas("Modelos\\HuggingFace\\hub\\models--a--b\\blobs\\x", 100_000);
        mas("Modelos\\HuggingFace\\hub\\models--a--vacio\\refs\\main", 4);
        std::fs::create_dir_all(t.path().join("P")).unwrap();
        std::fs::write(t.path().join("P").join("c.yaml"), "m: Q-00002-of-00002.gguf\n  # m: viejo.gguf\n").unwrap();
        let p: Programa = toml::from_str("id='p'\nnombre='P'\ncategoria='Texto'\ncarpeta='{raiz}\\P'\nmodelos=['a/B']\nmodelos_en=['c.yaml']").unwrap();
        let v: Vec<_> = todos(&[p], &r).into_iter().map(|m| (m.nombre, m.bytes, m.partes, m.usan.len())).collect();
        assert_eq!(v, [("q".into(), MINIMO + 10, 2, 1), ("viejo".into(), MINIMO, 1, 0), ("b".into(), 100_000, 1, 1)]);
    }
}
