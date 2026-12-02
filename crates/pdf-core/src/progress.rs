use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use crate::error::{Error, Result};

/// Reçoit l'avancement d'un traitement. Les implémentations doivent être
/// bon marché : un outil peut l'appeler une fois par page.
pub trait Progress: Send + Sync {
    /// `done` unités traitées sur `total` (pages, images, octets…).
    fn report(&self, done: u64, total: u64);
}

/// Progression ignorée (tests, appels internes).
pub struct NoProgress;

impl Progress for NoProgress {
    fn report(&self, _done: u64, _total: u64) {}
}

impl<F: Fn(u64, u64) + Send + Sync> Progress for F {
    fn report(&self, done: u64, total: u64) {
        self(done, total)
    }
}

/// Jeton d'annulation partagé entre la file de tâches et l'outil. L'outil
/// appelle `check()` entre deux unités de travail.
#[derive(Clone, Default, Debug)]
pub struct CancelToken(Arc<AtomicBool>);

impl CancelToken {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn cancel(&self) {
        self.0.store(true, Ordering::SeqCst);
    }

    pub fn is_cancelled(&self) -> bool {
        self.0.load(Ordering::SeqCst)
    }

    pub fn check(&self) -> Result<()> {
        if self.is_cancelled() {
            Err(Error::Cancelled)
        } else {
            Ok(())
        }
    }
}
