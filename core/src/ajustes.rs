//! Los ajustes importantes de un programa, para cambiarlos con un formulario. Cada uno es un trozo de su archivo de
//! configuración que se encuentra con una expresión regular: se cambia solo ese trozo, y los comentarios y el resto del
//! archivo se quedan como estaban.

use anyhow::{Context, Result, bail, ensure};
use regex::Regex;

use crate::manifiesto::{Ajuste, TipoAjuste};

fn patron(a: &Ajuste) -> Result<Regex> {
    let re = Regex::new(&a.patron).with_context(|| format!("el patrón de «{}» no es válido", a.titulo))?;
    ensure!(re.captures_len() == 2, "el patrón de «{}» tiene que llevar un grupo: el valor", a.titulo);
    Ok(re)
}

/// El valor que tiene (el primero, si sale varias veces), o `None` si el archivo no lo lleva.
pub fn leer(a: &Ajuste, texto: &str) -> Result<Option<String>> {
    Ok(patron(a)?.captures(texto).and_then(|c| c.get(1)).map(|m| m.as_str().to_string()))
}

fn comprobar(a: &Ajuste, valor: &str) -> Result<()> {
    match &a.tipo {
        TipoAjuste::Opciones { opciones } => ensure!(opciones.iter().any(|o| o.valor == valor), "«{}»: «{valor}» no es una de sus opciones", a.titulo),
        TipoAjuste::Si { si, no } => ensure!(valor == si || valor == no, "«{}» es sí o no", a.titulo),
        TipoAjuste::Numero { minimo, maximo, .. } => {
            let Ok(n) = valor.parse::<i64>() else { bail!("«{}» tiene que ser un número entero", a.titulo) };
            ensure!(n >= *minimo && n <= *maximo, "«{}» va de {minimo} a {maximo}", a.titulo);
        }
    }
    Ok(())
}

/// Cambia el valor en todos los sitios donde sale.
pub fn poner(a: &Ajuste, texto: &str, valor: &str) -> Result<String> {
    comprobar(a, valor)?;
    let re = patron(a)?;
    let mut out = String::with_capacity(texto.len());
    let mut hasta = 0;
    for m in re.captures_iter(texto).filter_map(|c| c.get(1)) {
        out.push_str(&texto[hasta..m.start()]);
        out.push_str(valor);
        hasta = m.end();
    }
    ensure!(hasta > 0, "el archivo no lleva «{}»: ponlo a mano", a.titulo);
    out.push_str(&texto[hasta..]);
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ajuste(t: &str) -> Ajuste {
        toml::from_str(&format!("en='c'\ntitulo='X'\n{t}")).unwrap()
    }

    #[test]
    fn cambia_solo_el_valor() {
        let a = ajuste("patron='(?m)^ctx = (\\d+)'\ntipo='numero'\nminimo=1\nmaximo=99");
        let t = "; ctx = 5 (comentario)\nctx = 10\notro = 1\nctx = 20\n";
        assert_eq!(leer(&a, t).unwrap().as_deref(), Some("10"));
        assert_eq!(poner(&a, t, "32").unwrap(), "; ctx = 5 (comentario)\nctx = 32\notro = 1\nctx = 32\n");
        assert!(poner(&a, t, "100").is_err());
        assert!(poner(&a, t, "1\nmalo = 2").is_err());
        assert!(poner(&a, "nada", "3").is_err());
        let b = ajuste("patron='m: (\\w+)'\ntipo='opciones'\nopciones=[{valor='auto',texto='Auto'}]");
        assert!(poner(&b, "m: x", "otra").is_err());
        assert_eq!(poner(&b, "m: x", "auto").unwrap(), "m: auto");
    }

    #[test]
    fn los_del_repo_se_encuentran_en_su_archivo() {
        let repo = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap().to_path_buf();
        let r = crate::Raiz::de_repo(repo).unwrap();
        for p in crate::manifiesto::cargar(&r).0 {
            for a in &p.ajustes {
                assert!(p.configuracion.iter().any(|c| c.ruta == a.en), "{}: «{}» está en {}, que no es una configuración suya", p.id, a.titulo, a.en);
                // En otro PC los programas pueden no estar: entonces solo se comprueba el patrón.
                if let Ok(t) = std::fs::read_to_string(p.carpeta(&r).join(r.expandir(&a.en))) {
                    let v = leer(a, &t).unwrap().unwrap_or_else(|| panic!("{}: no se encuentra «{}»", p.id, a.titulo));
                    assert_eq!(poner(a, &t, &v).map_err(|e| format!("{}: {e:#}", p.id)).unwrap().len() > 0, true);
                } else {
                    patron(a).unwrap();
                }
            }
        }
    }
}
