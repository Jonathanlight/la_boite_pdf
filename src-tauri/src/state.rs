use std::path::Path;
use std::time::Duration;

use parking_lot::Mutex;
use pdf_core::jobs::JobQueue;
use pdf_core::workspace::TempWorkspace;
use pdf_core::Error;

use crate::sidecars::{self, SidecarStatus};

pub struct AppState {
    /// `None` après la fermeture : le dossier temporaire a été purgé.
    queue: Mutex<Option<std::sync::Arc<JobQueue>>>,
    pub sidecars: Vec<SidecarStatus>,
}

impl AppState {
    pub fn new(cache_dir: &Path, resource_dir: Option<&Path>) -> Result<Self, Error> {
        let tmp_base = cache_dir.join("tmp");
        let purged = TempWorkspace::purge_stale(&tmp_base, Duration::from_secs(60));
        if purged > 0 {
            tracing::info!(purged, "dossiers temporaires orphelins supprimés");
        }
        let queue = JobQueue::new(TempWorkspace::new(Some(&tmp_base))?, 0)?;
        Ok(AppState {
            queue: Mutex::new(Some(std::sync::Arc::new(queue))),
            sidecars: sidecars::detect(resource_dir),
        })
    }

    pub fn queue(&self) -> Result<std::sync::Arc<JobQueue>, Error> {
        self.queue
            .lock()
            .clone()
            .ok_or_else(|| Error::Internal("application en cours de fermeture".into()))
    }

    /// Appelé à la fermeture : libère la file, ce qui supprime le dossier
    /// temporaire de la session.
    pub fn shutdown(&self) {
        self.queue.lock().take();
    }
}
