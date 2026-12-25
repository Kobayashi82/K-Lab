//! Algo que se mide cada vez que se pide, pero que no se hace esperar: con el PC muy cargado, medir puede tardar muchos
//! segundos, y entonces vale lo último que se midió. Solo se mide una vez a la vez, lo pidan los que lo pidan.

use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

use tokio::sync::watch;

/// Una medida y cuándo se empezó.
type Medida<T> = Option<(Instant, Arc<T>)>;

pub struct Pronta<T> {
    ultima: watch::Sender<Medida<T>>,
    midiendo: AtomicBool,
}

impl<T: Send + Sync + 'static> Pronta<T> {
    pub fn new() -> Self {
        Pronta { ultima: watch::Sender::new(None), midiendo: AtomicBool::new(false) }
    }

    fn empezar(self: &Arc<Self>, medir: impl FnOnce() -> Option<T> + Send + 'static) {
        if self.midiendo.swap(true, Ordering::AcqRel) {
            return;
        }
        let yo = self.clone();
        tokio::task::spawn_blocking(move || {
            let inicio = Instant::now();
            let acabada = crate::al_salir(|| yo.midiendo.store(false, Ordering::Release));
            let r = medir();
            // Antes de avisar: el que necesite otra más nueva la empieza en cuanto lo sepa.
            drop(acabada);
            if let Some(r) = r {
                yo.ultima.send_replace(Some((inicio, Arc::new(r))));
            }
        });
    }

    /// Una medida empezada después de pedirla o, si no está en `espera`, la última que haya, con su antigüedad. Sin
    /// ninguna, lo que tarde.
    pub async fn pedir(self: &Arc<Self>, espera: Duration, medir: impl FnOnce() -> Option<T> + Clone + Send + 'static) -> (Duration, Arc<T>) {
        let llega = Instant::now();
        let mut rx = self.ultima.subscribe();
        let nueva = async {
            loop {
                if let Some((t, v)) = &*rx.borrow_and_update()
                    && *t >= llega
                {
                    return (Duration::ZERO, v.clone());
                }
                self.empezar(medir.clone());
                // No falla: el que avisa es `self`.
                let _ = rx.changed().await;
            }
        };
        tokio::pin!(nueva);
        if let Ok(r) = tokio::time::timeout(espera, &mut nueva).await {
            return r;
        }
        let ultima = self.ultima.borrow().clone();
        match ultima {
            Some((t, v)) => (t.elapsed(), v),
            None => nueva.await,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicU32;

    #[test]
    fn no_se_hace_esperar() {
        const POCO: Duration = Duration::from_millis(100);
        let rt = tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_time().build().unwrap();
        rt.block_on(async {
            let p = Arc::new(Pronta::new());
            let n = Arc::new(AtomicU32::new(0));
            let medir = |ms: u64| {
                let n = n.clone();
                move || {
                    std::thread::sleep(Duration::from_millis(ms));
                    Some(n.fetch_add(1, Ordering::Relaxed) + 1)
                }
            };
            // Sin ninguna, se espera aunque tarde.
            let (hace, v) = p.pedir(POCO, medir(300)).await;
            assert_eq!((hace, *v), (Duration::ZERO, 1));
            // Va lenta: la de antes, y al momento.
            let t = Instant::now();
            let (hace, v) = p.pedir(POCO, medir(800)).await;
            assert!(*v == 1 && hace >= POCO && t.elapsed() < Duration::from_millis(600), "{v} {hace:?} {:?}", t.elapsed());
            // Varios a la vez: la que ya iba, y una más para todos.
            let (a, b) = tokio::join!(p.pedir(Duration::from_secs(9), medir(1)), p.pedir(Duration::from_secs(9), medir(1)));
            assert_eq!((*a.1, *b.1, n.load(Ordering::Relaxed)), (3, 3, 3));
            // Una que falla no la estropea, y la siguiente se vuelve a medir.
            assert_eq!(*p.pedir(POCO, || None).await.1, 3);
            assert_eq!(*p.pedir(Duration::from_secs(9), medir(1)).await.1, 4);
        });
    }
}
