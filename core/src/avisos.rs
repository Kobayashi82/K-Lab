//! Lo que le pasa al propio K-Lab y el usuario tiene que saber (datos que se han tenido que recuperar, un puerto ocupado, un
//! certificado que caduca): sale en los avisos del Resumen hasta que se arregla o se quita.

use std::collections::BTreeMap;

use parking_lot::Mutex;
use serde::Serialize;

use crate::apunta;

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Aviso {
    /// De qué es: hay uno de cada.
    pub tema: String,
    pub texto: String,
    #[serde(skip)]
    visto: bool,
}

static AVISOS: Mutex<BTreeMap<String, Aviso>> = Mutex::new(BTreeMap::new());

/// Lo que pasa con un tema; sin texto, ya no pasa nada. Lo que se repite no se apunta otra vez, ni vuelve si se había quitado.
pub fn poner(tema: &str, texto: Option<String>) {
    let mut a = AVISOS.lock();
    match texto {
        None => {
            a.remove(tema);
        }
        Some(t) if a.get(tema).is_some_and(|x| x.texto == t) => {}
        Some(texto) => {
            apunta!("{tema}: {texto}");
            a.insert(tema.into(), Aviso { tema: tema.into(), texto, visto: false });
        }
    }
}

/// El usuario ya lo ha visto.
pub fn quitar(tema: &str) {
    if let Some(a) = AVISOS.lock().get_mut(tema) {
        a.visto = true;
    }
}

pub fn ver() -> Vec<Aviso> {
    AVISOS.lock().values().filter(|a| !a.visto).cloned().collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uno_de_cada_hasta_que_se_quita_o_se_arregla() {
        let mio = || ver().into_iter().filter(|a| a.tema == "prueba").map(|a| a.texto).collect::<Vec<_>>();
        poner("prueba", Some("a".into()));
        quitar("prueba");
        poner("prueba", Some("a".into()));
        assert!(mio().is_empty());
        poner("prueba", Some("b".into()));
        assert_eq!(mio(), ["b"]);
        poner("prueba", None);
        assert!(mio().is_empty());
    }
}
