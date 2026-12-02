use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use crate::error::{Error, Result};

const PREFIX: &str = "laboitepdf-session-";

/// Dossier temporaire de session. Tous les fichiers intermédiaires y sont
/// écrits ; il est supprimé à la libération (fermeture de l'app ou fin de
/// la commande CLI).
#[derive(Debug)]
pub struct TempWorkspace {
    dir: tempfile::TempDir,
}

impl TempWorkspace {
    /// Crée le dossier de session sous `base` (par défaut, le dossier
    /// temporaire du système).
    pub fn new(base: Option<&Path>) -> Result<Self> {
        let base = base
            .map(Path::to_path_buf)
            .unwrap_or_else(std::env::temp_dir);
        fs::create_dir_all(&base).map_err(|e| Error::io(&base, e))?;
        let dir = tempfile::Builder::new()
            .prefix(PREFIX)
            .tempdir_in(&base)
            .map_err(|e| Error::io(&base, e))?;
        Ok(TempWorkspace { dir })
    }

    pub fn path(&self) -> &Path {
        self.dir.path()
    }

    /// Sous-dossier propre à une exécution d'outil.
    pub fn task_dir(&self, name: &str) -> Result<PathBuf> {
        let p = self.dir.path().join(name);
        fs::create_dir_all(&p).map_err(|e| Error::io(&p, e))?;
        Ok(p)
    }

    /// Supprime les dossiers de session laissés par une exécution
    /// interrompue (plantage, arrêt forcé) depuis plus de `older_than`.
    pub fn purge_stale(base: &Path, older_than: Duration) -> usize {
        let Ok(entries) = fs::read_dir(base) else {
            return 0;
        };
        let now = SystemTime::now();
        let mut removed = 0;
        for entry in entries.flatten() {
            if !entry.file_name().to_string_lossy().starts_with(PREFIX) {
                continue;
            }
            let old_enough = entry
                .metadata()
                .and_then(|m| m.modified())
                .ok()
                .and_then(|t| now.duration_since(t).ok())
                .is_some_and(|age| age >= older_than);
            if old_enough && fs::remove_dir_all(entry.path()).is_ok() {
                removed += 1;
            }
        }
        removed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn workspace_is_removed_on_drop() {
        let base = tempfile::tempdir().unwrap();
        let ws = TempWorkspace::new(Some(base.path())).unwrap();
        let task = ws.task_dir("t1").unwrap();
        fs::write(task.join("x.pdf"), b"x").unwrap();
        let root = ws.path().to_path_buf();
        drop(ws);
        assert!(!root.exists());
    }

    #[test]
    fn purge_stale_only_touches_our_folders() {
        let base = tempfile::tempdir().unwrap();
        fs::create_dir(base.path().join(format!("{PREFIX}old"))).unwrap();
        fs::create_dir(base.path().join("autre-app")).unwrap();
        let removed = TempWorkspace::purge_stale(base.path(), Duration::ZERO);
        assert_eq!(removed, 1);
        assert!(base.path().join("autre-app").exists());
    }
}
