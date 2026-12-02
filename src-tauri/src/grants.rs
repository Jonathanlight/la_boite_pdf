//! Liste blanche des fichiers accessibles depuis l'interface. Un chemin y
//! entre seulement s'il a été choisi dans un dialogue, déposé dans la
//! fenêtre, produit par l'app ou ouvert récemment par l'utilisateur. Une
//! page web compromise ne peut donc pas faire lire un fichier arbitraire.

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

use parking_lot::Mutex;
use pdf_core::Error;

const MAX_RECENTS: usize = 12;

pub struct Grants {
    granted: Mutex<HashSet<PathBuf>>,
    recents: Mutex<Vec<PathBuf>>,
    recents_file: PathBuf,
}

fn canonical(path: &Path) -> Option<PathBuf> {
    fs::canonicalize(path).ok()
}

impl Grants {
    pub fn new(data_dir: &Path) -> Self {
        let recents_file = data_dir.join("recents.json");
        let recents: Vec<PathBuf> = fs::read(&recents_file)
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        let granted = recents.iter().filter_map(|p| canonical(p)).collect();
        Grants {
            granted: Mutex::new(granted),
            recents: Mutex::new(recents),
            recents_file,
        }
    }

    pub fn grant<I: IntoIterator<Item = PathBuf>>(&self, paths: I) {
        let mut set = self.granted.lock();
        for p in paths {
            if let Some(c) = canonical(&p) {
                set.insert(c);
            }
        }
    }

    /// Vérifie qu'un fichier (ou dossier) a été autorisé, ou se trouve dans
    /// un dossier autorisé.
    pub fn check(&self, path: &Path) -> Result<PathBuf, Error> {
        let c = canonical(path)
            .ok_or_else(|| Error::io(path, std::io::Error::from(std::io::ErrorKind::NotFound)))?;
        let set = self.granted.lock();
        let ok = set.contains(&c) || c.ancestors().skip(1).any(|a| set.contains(a));
        if ok {
            Ok(c)
        } else {
            Err(Error::io(
                path,
                std::io::Error::new(std::io::ErrorKind::PermissionDenied, "fichier non autorisé"),
            ))
        }
    }

    pub fn add_recent(&self, path: &Path) {
        let mut recents = self.recents.lock();
        recents.retain(|p| p != path);
        recents.insert(0, path.to_path_buf());
        recents.truncate(MAX_RECENTS);
        if let Ok(bytes) = serde_json::to_vec(&*recents) {
            if let Some(dir) = self.recents_file.parent() {
                let _ = fs::create_dir_all(dir);
            }
            let _ = fs::write(&self.recents_file, bytes);
        }
    }

    pub fn recents(&self) -> Vec<PathBuf> {
        self.recents
            .lock()
            .iter()
            .filter(|p| p.exists())
            .cloned()
            .collect()
    }
}
