//! Localisation des composants externes (LibreOffice, Tesseract) et
//! exécution avec délai maximal.

use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output};
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use crate::error::{Error, Result};
use crate::progress::CancelToken;

pub struct Sidecar {
    pub id: &'static str,
    configured: OnceLock<PathBuf>,
    env: &'static str,
    exe: &'static [&'static str],
    well_known: &'static [&'static str],
}

impl Sidecar {
    /// Chemin fourni par l'application (composant embarqué).
    pub fn set_path(&self, path: PathBuf) {
        let _ = self.configured.set(path);
    }

    pub fn locate(&self) -> Result<PathBuf> {
        if let Some(p) = self.configured.get().filter(|p| p.is_file()) {
            return Ok(p.clone());
        }
        if let Some(p) = std::env::var_os(self.env)
            .map(PathBuf::from)
            .filter(|p| p.is_file())
        {
            return Ok(p);
        }
        let in_path = std::env::var_os("PATH").and_then(|paths| {
            std::env::split_paths(&paths)
                .find_map(|d| self.exe.iter().map(|e| d.join(e)).find(|p| p.is_file()))
        });
        in_path
            .or_else(|| {
                self.well_known
                    .iter()
                    .map(PathBuf::from)
                    .find(|p| p.is_file())
            })
            .ok_or_else(|| Error::MissingComponent(self.id.into()))
    }
}

pub static LIBREOFFICE: Sidecar = Sidecar {
    id: "libreoffice",
    configured: OnceLock::new(),
    env: "LABOITEPDF_SOFFICE",
    exe: &["soffice", "soffice.exe", "libreoffice"],
    well_known: &[
        "/Applications/LibreOffice.app/Contents/MacOS/soffice",
        r"C:\Program Files\LibreOffice\program\soffice.exe",
        r"C:\Program Files (x86)\LibreOffice\program\soffice.exe",
        "/usr/bin/soffice",
        "/usr/lib/libreoffice/program/soffice",
        "/opt/libreoffice/program/soffice",
    ],
};

pub static TESSERACT: Sidecar = Sidecar {
    id: "tesseract",
    configured: OnceLock::new(),
    env: "LABOITEPDF_TESSERACT",
    exe: &["tesseract", "tesseract.exe"],
    well_known: &[
        "/opt/homebrew/bin/tesseract",
        "/usr/local/bin/tesseract",
        r"C:\Program Files\Tesseract-OCR\tesseract.exe",
        "/usr/bin/tesseract",
    ],
};

/// Attend la fin du processus, en l'arrêtant s'il dépasse `timeout` ou si
/// la tâche est annulée.
pub fn wait(
    mut child: Child,
    timeout: Duration,
    cancel: &CancelToken,
    what: &Path,
) -> Result<Output> {
    let start = Instant::now();
    loop {
        match child.try_wait().map_err(|e| Error::io(what, e))? {
            Some(_) => return child.wait_with_output().map_err(|e| Error::io(what, e)),
            None if cancel.is_cancelled() => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(Error::Cancelled);
            }
            None if start.elapsed() > timeout => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(Error::Internal(format!(
                    "délai dépassé ({} s)",
                    timeout.as_secs()
                )));
            }
            None => std::thread::sleep(Duration::from_millis(100)),
        }
    }
}

pub fn command(path: &Path) -> Command {
    let mut c = Command::new(path);
    c.stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped());
    c
}
