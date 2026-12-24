//! Para que un fallo inesperado no deje nada a medias: marcas que se quitan siempre y vigilantes que no se mueren.

use std::panic::{AssertUnwindSafe, catch_unwind};

pub struct AlSalir<F: FnMut()>(F);

impl<F: FnMut()> Drop for AlSalir<F> {
    fn drop(&mut self) {
        (self.0)();
    }
}

/// Lo hace al soltarse lo que devuelve: también si por medio algo falla.
#[must_use = "sin guardarlo, lo hace ya"]
pub fn al_salir<F: FnMut()>(f: F) -> AlSalir<F> {
    AlSalir(f)
}

/// Una vuelta de un hilo que no puede faltar. Si falla queda en el registro (lo apunta el gancho de `main`), y se sigue con
/// la siguiente. `None` si ha fallado.
pub fn aguantar<T>(f: impl FnOnce() -> T) -> Option<T> {
    catch_unwind(AssertUnwindSafe(f)).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lo_hace_aunque_falle() {
        let n = std::cell::Cell::new(0);
        assert_eq!(
            aguantar(|| {
                let _ya = al_salir(|| n.set(n.get() + 1));
                assert!(n.get() > 5, "a propósito");
            }),
            None
        );
        assert_eq!((aguantar(|| 3), n.get()), (Some(3), 1));
    }
}
