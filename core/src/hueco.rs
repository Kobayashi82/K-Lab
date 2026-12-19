//! Hacer sitio en la gráfica cuando un programa lo necesita y otro la ocupa sin pedir turno (ACE Music, ACE Step,
//! ComfyUI...). Aquí solo se decide; lo demás, en `app/src/hueco.rs`.
//!
//! - Lo de menos prioridad que lleva un rato sin usarse se libera solo.
//! - Lo de igual o más prioridad, o lo que se está usando, se pregunta.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Nivel {
    Baja,
    #[default]
    Normal,
    Alta,
}

/// Con este rato sin tocar la gráfica, un programa no está haciendo nada.
pub const QUIETO_S: f64 = 60.0;

/// Un programa que ocupa la gráfica.
#[derive(Debug, Clone)]
pub struct Ocupa {
    pub id: String,
    pub vram: u64,
    /// Lo que lleva sin usarla.
    pub quieto_s: f64,
    pub prioridad: Nivel,
}

#[derive(Debug, Default, PartialEq)]
pub struct Plan {
    /// Se liberan sin preguntar.
    pub solos: Vec<String>,
    /// Los que harían falta además, si el usuario quiere.
    pub preguntar: Vec<String>,
}

/// Qué liberar para que queden `necesita` MB a un programa de prioridad `mia`. Primero lo menos importante y, dentro de
/// eso, lo que lleva más sin usarse.
pub fn decidir(necesita: u64, mut libre: u64, mia: Nivel, mut otros: Vec<Ocupa>) -> Plan {
    otros.sort_by(|a, b| a.prioridad.cmp(&b.prioridad).then(b.quieto_s.total_cmp(&a.quieto_s)));
    let (solos, dudas): (Vec<Ocupa>, Vec<Ocupa>) = otros.into_iter().partition(|o| o.prioridad < mia && o.quieto_s >= QUIETO_S);
    let mut coger = |l: Vec<Ocupa>| {
        let mut v = Vec::new();
        for o in l {
            if libre >= necesita {
                break;
            }
            libre += o.vram;
            v.push(o.id);
        }
        v
    };
    Plan { solos: coger(solos), preguntar: coger(dudas) }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn o(id: &str, vram: u64, quieto_s: f64, prioridad: Nivel) -> Ocupa {
        Ocupa { id: id.into(), vram, quieto_s, prioridad }
    }
    fn plan(solos: &[&str], preguntar: &[&str]) -> Plan {
        let v = |l: &[&str]| l.iter().map(|s| s.to_string()).collect();
        Plan { solos: v(solos), preguntar: v(preguntar) }
    }
    use Nivel::*;

    #[test]
    fn decide() {
        let music = |q, n| o("music", 5300, q, n);
        // Cabe: nada. Menos prioridad y quieto: solo. Igual, o usándose: se pregunta.
        assert_eq!(decidir(3000, 4000, Normal, vec![music(900., Baja)]), plan(&[], &[]));
        assert_eq!(decidir(8000, 4000, Normal, vec![music(900., Baja)]), plan(&["music"], &[]));
        assert_eq!(decidir(8000, 4000, Normal, vec![music(900., Normal)]), plan(&[], &["music"]));
        assert_eq!(decidir(8000, 4000, Alta, vec![music(5., Baja)]), plan(&[], &["music"]));
        assert_eq!(decidir(8000, 4000, Baja, vec![music(900., Alta)]), plan(&[], &["music"]));
    }

    #[test]
    fn lo_justo_y_en_orden() {
        let l = || vec![o("a", 2000, 100., Normal), o("b", 2000, 900., Normal), o("c", 2000, 70., Baja), o("d", 2000, 10., Baja)];
        assert_eq!(decidir(3000, 1000, Alta, l()), plan(&["c"], &[]));
        assert_eq!(decidir(6000, 1000, Alta, l()), plan(&["c", "b", "a"], &[]));
        assert_eq!(decidir(8000, 1000, Alta, l()), plan(&["c", "b", "a"], &["d"]));
        assert_eq!(decidir(6000, 1000, Normal, l()), plan(&["c"], &["d", "b"]));
    }
}
