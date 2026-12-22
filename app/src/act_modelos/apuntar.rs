//! Averiguar de dónde salió un modelo que K-Lab no conoce, para apuntarlo en `origenes.json`. Solo vale lo que se puede
//! comprobar: un archivo con la misma suma. Se busca en Civitai (por la suma) y en Hugging Face (por el nombre). Si no
//! aparece, se le pregunta al usuario, y lo que diga también se comprueba.

use std::time::UNIX_EPOCH;

use klab_core::modelos::Modelo;

use super::*;

/// Lo que no se ha encontrado se vuelve a buscar pasado este tiempo.
const OTRA_VEZ_S: f64 = 7.0 * 24.0 * 3600.0;
/// Con menos puede que aún se esté copiando.
const QUIETO_S: f64 = 600.0;
/// Los repos que se miran por dentro en cada búsqueda.
const MAX_REPOS: usize = 25;
/// Las versiones anteriores de una página en las que se busca un archivo.
const MAX_COMMITS: usize = 30;

/// Un modelo del que no se sabe de dónde salió.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub(super) struct Perdido {
    pub nombre: String,
    pub bytes: u64,
    sha256: String,
    intento: f64,
}

/// A qué apunta un enlace que ha pegado el usuario.
#[derive(Debug, PartialEq)]
pub(super) enum Enlace {
    Hf { repo: String, commit: Option<String>, archivo: Option<String> },
    /// Uno de los dos, por lo menos.
    Civitai { modelo: Option<u64>, version: Option<u64> },
}

pub(super) fn entender(enlace: &str) -> Result<Enlace> {
    static EN_HF: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^(?:https?://(?:www\.)?(?:huggingface\.co|hf\.co)/)?([\w.-]+/[\w.-]+)(?:/(?:blob|resolve|tree)/([^/?#]+)(?:/([^?#]+))?)?/?(?:[?#].*)?$").unwrap());
    static EN_CIVITAI: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^https?://(?:www\.)?civitai\.(?:com|red|green)/(models|api/download/models)/(\d+)").unwrap());
    static VERSION: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[?&]modelVersionId=(\d+)").unwrap());
    let e = enlace.trim();
    if let Some(c) = EN_CIVITAI.captures(e) {
        let n: Option<u64> = c[2].parse().ok();
        return Ok(match &c[1] {
            "models" => Enlace::Civitai { modelo: n, version: VERSION.captures(e).and_then(|v| v[1].parse().ok()) },
            _ => Enlace::Civitai { modelo: None, version: n },
        });
    }
    let c = EN_HF.captures(e).filter(|c| !["datasets/", "spaces/", "collections/", "papers/", "docs/"].iter().any(|x| c[1].starts_with(x)) && !c[1].contains(".."));
    let c = c.context("ese enlace no es de un modelo de Hugging Face ni de Civitai")?;
    Ok(Enlace::Hf { repo: c[1].into(), commit: c.get(2).map(|x| x.as_str().into()).filter(|x: &String| x != "main"), archivo: c.get(3).map(|x| x.as_str().trim_end_matches('/').replace("%20", " ")).filter(|x| !x.is_empty()) })
}

/// Un modelo de Civitai, entero, y la versión a la que apunta el enlace.
pub(super) fn civitai(modelo: Option<u64>, version: Option<u64>) -> Result<(Value, Option<u64>)> {
    let id = match (modelo, version) {
        (Some(m), _) => m,
        (None, Some(v)) => json_de(&format!("https://civitai.com/api/v1/model-versions/{v}"))?["modelId"].as_u64().context("Civitai no conoce esa versión")?,
        _ => bail!("a ese enlace le falta el número del modelo"),
    };
    Ok((json_de(&format!("https://civitai.com/api/v1/models/{id}"))?, version))
}

pub(super) fn origen_civitai(modelo: u64, version: u64, titulo: String, sha256: &str, archivada: bool) -> Origen {
    let web = if archivada { "civarchive.com" } else { "civitai.com" };
    let resto = [("titulo".to_string(), json!(titulo)), ("url".to_string(), json!(format!("https://{web}/models/{modelo}?modelVersionId={version}"))), ("seguro".to_string(), json!(true))];
    Origen { civitai: Some(modelo), version: Some(version), sha256: Some(sha256.into()), resto: resto.into_iter().collect(), ..Default::default() }
}

pub(super) fn origen_hf(repo: &str, archivo: &str, commit: &str, sha256: Option<String>, seguro: bool) -> Origen {
    Origen { repo: Some(repo.into()), archivo: Some(archivo.into()), commit: Some(commit.into()), sha256, resto: [("seguro".to_string(), json!(seguro))].into_iter().collect(), ..Default::default() }
}

/// Por la suma, en Civitai.
fn en_civitai(sha: &str) -> Result<Option<Origen>> {
    let v = match json_de(&format!("https://civitai.com/api/v1/model-versions/by-hash/{sha}")) {
        Ok(v) => v,
        Err(e) if pasajero(&format!("{e:#}")) => return Err(e),
        Err(_) => return Ok(None),
    };
    let (Some(m), Some(x)) = (v["modelId"].as_u64(), v["id"].as_u64()) else { return Ok(None) };
    Ok(Some(origen_civitai(m, x, format!("{} · {}", v.pointer("/model/name").and_then(Value::as_str).unwrap_or("?"), v["name"].as_str().unwrap_or("?")), sha, false)))
}

/// Lo que apuntó LoRA Manager al lado del archivo. Sirve para lo que Civitai ya ha quitado.
fn de_lora_manager(f: &Path, sha: &str) -> Option<Origen> {
    let v: Value = serde_json::from_slice(&std::fs::read(f.with_extension("metadata.json")).ok()?).ok()?;
    if !v["sha256"].as_str()?.eq_ignore_ascii_case(sha) {
        return None;
    }
    let c = &v["civitai"];
    Some(origen_civitai(c["modelId"].as_u64()?, c["id"].as_u64()?, format!("{} · {}", v["model_name"].as_str().unwrap_or("?"), c["name"].as_str().unwrap_or("?")), sha, true))
}

/// Con qué palabras se busca un archivo: su nombre, sin la variante, y el de su carpeta. Una carpeta como `multilingual`
/// sola no dice nada: también se busca con la de encima (`Laya\multilingual` → `Laya-multilingual`).
fn buscas(m: &Modelo) -> Vec<String> {
    let n = m.nombre.as_str();
    let generico = ["model", "weights", "pytorch_model", "diffusion_pytorch_model", "encoder", "decoder"].contains(&n.to_lowercase().as_str());
    let mut partes = m.carpeta.rsplit('\\').filter(|x| !x.is_empty());
    let carpeta = partes.next().unwrap_or_default().to_string();
    let limpio = noticias::sin_envase(n);
    let mut v = if generico { vec![] } else { vec![n.to_string(), limpio.clone(), limpio.replace('_', "-"), limpio.replace(['_', '-'], " ")] };
    if let Some(arriba) = partes.next() {
        v.extend([format!("{arriba}-{carpeta}").replace(' ', "-"), format!("{arriba} {carpeta}")]);
    }
    v.extend([carpeta.replace(' ', "-"), carpeta]);
    let mut vistas = BTreeSet::new();
    v.retain(|x| x.len() > 3 && vistas.insert(x.to_lowercase()));
    v
}

/// Si el archivo está en esa lista de un repo: cómo se llama allí y si la suma lo confirma.
fn en_arbol(a: &Arbol, nombre: &str, bytes: u64, sha: &str) -> Option<(String, bool)> {
    let llama = |k: &str| k.rsplit('/').next().unwrap_or(k).eq_ignore_ascii_case(nombre);
    let mut iguales: Vec<&String> = a.iter().filter(|(_, r)| r.sha256.as_deref() == Some(sha)).map(|(k, _)| k).collect();
    iguales.sort_by_key(|k| !llama(k));
    if let Some(k) = iguales.first() {
        return Some((k.to_string(), true));
    }
    // Los que piden aceptar condiciones esconden la suma: mismo nombre y mismo tamaño exacto.
    a.iter().find(|(k, r)| r.sha256.is_none() && r.oid.starts_with(OCULTA) && r.bytes == bytes && llama(k)).map(|(k, _)| (k.clone(), false))
}

/// Por el nombre, en Hugging Face. De cada repo se miran las sumas.
fn en_hf(m: &Modelo, sha: &str) -> Result<Option<Origen>> {
    let archivo = nombre_de(Path::new(&m.ruta));
    let bytes = std::fs::metadata(&m.ruta)?.len();
    let (mut primero, mut luego): (Vec<(String, String)>, Vec<(String, String)>) = (vec![], vec![]);
    for q in buscas(m) {
        let v = noticias::hf(&format!("{HF}?search={}&limit=20&sort=downloads&full=true", escapar(&q)))?;
        for x in v.as_array().into_iter().flatten() {
            let (Some(r), Some(c)) = (x["id"].as_str(), x["sha"].as_str()) else { continue };
            let r = (r.to_string(), c.to_string());
            if primero.contains(&r) || luego.contains(&r) {
                continue;
            }
            let suyo = x["siblings"].as_array().into_iter().flatten().filter_map(|s| s["rfilename"].as_str()).any(|f| f.rsplit('/').next().is_some_and(|f| f.eq_ignore_ascii_case(&archivo)));
            if suyo { primero.push(r) } else { luego.push(r) }
        }
    }
    let mut dudoso = None;
    for (repo, commit) in primero.into_iter().chain(luego).take(MAX_REPOS) {
        let Ok(a) = arbol(&repo, &commit) else { continue };
        match en_arbol(&a, &archivo, bytes, sha) {
            Some((k, true)) => return Ok(Some(origen_hf(&repo, &k, &commit, Some(sha.into()), true))),
            Some((k, false)) if dudoso.is_none() => dudoso = Some(origen_hf(&repo, &k, &commit, Some(sha.into()), false)),
            _ => {}
        }
    }
    Ok(dudoso)
}

/// Lo que hace un programa a partir de otro modelo: no está en ninguna página.
fn preparado(ruta: &Path, st: &App) -> bool {
    ruta.starts_with(st.raiz.raiz.join("Modelos").join("Texto").join("Strata"))
}

/// Apunta los modelos nuevos que se puedan reconocer. Los que no, quedan como perdidos.
pub(super) fn apuntar(st: &App) -> Result<()> {
    let (yo, datos) = (&st.act_modelos, st.datos.dir());
    let todos = leer_origenes(datos)?;
    let lista = st.detalles.modelos(&st.manifiestos(), &st.raiz, true);
    yo.cambiar(datos, |g| g.perdidos.retain(|k, _| Path::new(k).is_file() && !todos.contains_key(k)))?;
    let mut fallo = None;
    for m in lista.iter().filter(|m| !todos.contains_key(&m.ruta)) {
        let ruta = Path::new(&m.ruta);
        if m.grupo == "Hugging Face" {
            let o = Origen { repo: Some(format!("{}/{}", m.carpeta, m.nombre)), resto: [("seguro".to_string(), json!(true))].into_iter().collect(), ..Default::default() };
            yo.cambiar_origenes(datos, |x| {
                x.insert(m.ruta.clone(), o);
            })?;
            continue;
        }
        let Ok(meta) = std::fs::metadata(ruta) else { continue };
        let cambiado = meta.modified().ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map_or(0.0, |d| d.as_secs_f64());
        let antes = yo.con(datos, |g| g.perdidos.get(&m.ruta).cloned()).filter(|p| p.bytes == m.bytes);
        if preparado(ruta, st) || ahora() - cambiado < QUIETO_S || antes.as_ref().is_some_and(|p| ahora() - p.intento < OTRA_VEZ_S) {
            continue;
        }
        let res = (|| -> Result<(String, Option<Origen>)> {
            let sha = match antes {
                Some(p) => p.sha256,
                None => suma(ruta, &ring::digest::SHA256, b"")?,
            };
            let o = match en_civitai(&sha)? {
                Some(o) => Some(o),
                None => match en_hf(m, &sha)? {
                    Some(o) => Some(o),
                    None => de_lora_manager(ruta, &sha),
                },
            };
            Ok((sha, o))
        })();
        match res {
            Ok((_, Some(o))) => {
                yo.cambiar_origenes(datos, |x| {
                    x.insert(m.ruta.clone(), o);
                })?;
                yo.cambiar(datos, |g| g.perdidos.remove(&m.ruta))?;
            }
            Ok((sha256, None)) => {
                yo.cambiar(datos, |g| g.perdidos.insert(m.ruta.clone(), Perdido { nombre: m.nombre.clone(), bytes: m.bytes, sha256, intento: ahora() }))?;
            }
            // Sin conexión: mañana se vuelve a intentar. Los demás siguen.
            Err(e) => fallo = Some(e),
        }
    }
    fallo.map_or(Ok(()), Err)
}

/// El usuario dice de qué página salió un modelo. Solo se apunta si allí está ese mismo archivo.
pub fn decir(st: &App, ruta: &str, enlace: &str) -> Result<()> {
    let (yo, datos) = (&st.act_modelos, st.datos.dir());
    let lista = st.detalles.modelos(&st.manifiestos(), &st.raiz, false);
    let m = lista.iter().find(|m| m.ruta == ruta && m.grupo != "Hugging Face").context("no existe ese modelo")?;
    let e = entender(enlace)?;
    let f = Path::new(ruta);
    let sha = match yo.con(datos, |g| g.perdidos.get(ruta).cloned()).filter(|p| p.bytes == m.bytes) {
        Some(p) => p.sha256,
        None => suma(f, &ring::digest::SHA256, b"")?,
    };
    let o = match e {
        Enlace::Civitai { modelo, version } => {
            let (v, _) = civitai(modelo, version)?;
            let es = |x: &Value| x["files"].as_array().into_iter().flatten().any(|f| f.pointer("/hashes/SHA256").and_then(Value::as_str).is_some_and(|h| h.eq_ignore_ascii_case(&sha)));
            let x = v["modelVersions"].as_array().into_iter().flatten().find(|x| es(x)).context("ninguna de las versiones de esa página es este archivo")?;
            origen_civitai(v["id"].as_u64().context("respuesta rara de Civitai")?, x["id"].as_u64().unwrap_or(0), format!("{} · {}", v["name"].as_str().unwrap_or("?"), x["name"].as_str().unwrap_or("?")), &sha, false)
        }
        Enlace::Hf { repo, .. } => {
            let (nombre, bytes) = (nombre_de(f), std::fs::metadata(f)?.len());
            let v = noticias::hf(&format!("{HF}/{repo}/commits/main"))?;
            // Primero lo de ahora; si no está, las versiones de antes.
            let mut hallado = None;
            for c in v.as_array().into_iter().flatten().filter_map(|c| c["id"].as_str()).take(MAX_COMMITS) {
                if let Some((k, seguro)) = en_arbol(&arbol(&repo, c)?, &nombre, bytes, &sha) {
                    hallado = Some(origen_hf(&repo, &k, c, Some(sha.clone()), seguro));
                    break;
                }
            }
            hallado.context("en esa página no está este archivo, ni ahora ni en sus versiones anteriores")?
        }
    };
    yo.cambiar_origenes(datos, |x| {
        x.insert(ruta.into(), o);
    })?;
    yo.cambiar(datos, |g| {
        g.perdidos.remove(ruta);
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn entiende_los_enlaces() {
        let hf = |r: &str, c: Option<&str>, a: Option<&str>| Enlace::Hf { repo: r.into(), commit: c.map(Into::into), archivo: a.map(Into::into) };
        for (e, v) in [
            ("https://huggingface.co/tencent/Hy-MT3-7B-GGUF", hf("tencent/Hy-MT3-7B-GGUF", None, None)),
            (" tencent/Hy-MT3-7B-GGUF ", hf("tencent/Hy-MT3-7B-GGUF", None, None)),
            ("https://huggingface.co/a/b/tree/main", hf("a/b", None, None)),
            ("https://huggingface.co/a/b/blob/main/x/y%20z.gguf?download=true", hf("a/b", None, Some("x/y z.gguf"))),
            ("https://huggingface.co/a/b/resolve/abc/m.gguf", hf("a/b", Some("abc"), Some("m.gguf"))),
            ("https://civitai.com/models/12/nombre?modelVersionId=34", Enlace::Civitai { modelo: Some(12), version: Some(34) }),
            ("https://civitai.com/api/download/models/34?type=Model", Enlace::Civitai { modelo: None, version: Some(34) }),
        ] {
            assert_eq!(entender(e).unwrap(), v, "{e}");
        }
        for e in ["https://huggingface.co/datasets/a/b", "https://malo.es/a/b", "hola", "../..", "https://huggingface.co.malo.es/a/b"] {
            assert!(entender(e).is_err(), "{e}");
        }
    }

    #[test]
    fn solo_vale_la_misma_suma() {
        let r = |s: Option<&str>, oid: &str| Remoto { bytes: 5, oid: oid.into(), sha256: s.map(Into::into) };
        let a: Arbol = [("otro.gguf".to_string(), r(Some("aa"), "1")), ("x/m.gguf".to_string(), r(Some("aa"), "1")), ("y/m.gguf".to_string(), r(Some("bb"), "2"))].into();
        assert_eq!(en_arbol(&a, "m.gguf", 5, "aa"), Some(("x/m.gguf".into(), true)));
        assert_eq!(en_arbol(&a, "m.gguf", 5, "cc"), None);
        let a: Arbol = [("m.gguf".to_string(), r(None, &format!("{OCULTA}1")))].into();
        assert_eq!(en_arbol(&a, "m.gguf", 5, "cc"), Some(("m.gguf".into(), false)));
        assert_eq!(en_arbol(&a, "m.gguf", 6, "cc"), None);
    }
}
