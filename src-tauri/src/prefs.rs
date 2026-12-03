//! Préférences persistantes (dossier de données) : dossier de sortie par
//! défaut et langue. Le thème reste dans l'interface (localStorage).

use std::path::{Path, PathBuf};
use std::sync::Arc;

use parking_lot::Mutex;
use pdf_core::Error;
use serde::{Deserialize, Serialize};
use tauri::State;

use crate::commands::{CmdError, CmdResult};
use crate::grants::Grants;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Prefs {
    /// Dossier de sortie par défaut (`None` : à côté de l'original).
    pub output_dir: Option<PathBuf>,
    /// `fr`, `en`, ou `None` : langue du système.
    pub language: Option<String>,
    /// Outils d'intelligence locale (Ollama) : désactivés par défaut.
    pub intelligence: bool,
    /// Rechercher les mises à jour au démarrage : désactivé par défaut
    /// (aucune connexion sans action de l'utilisateur).
    pub auto_update: bool,
}

pub struct PrefsState {
    file: PathBuf,
    prefs: Mutex<Prefs>,
}

impl PrefsState {
    /// Charge les préférences ; le dossier de sortie redevient accessible.
    pub fn load(data_dir: &Path, grants: &Grants) -> Arc<Self> {
        let file = data_dir.join("preferences.json");
        let mut prefs: Prefs = std::fs::read_to_string(&file)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();
        match &prefs.output_dir {
            Some(d) if d.is_dir() => grants.grant([d.clone()]),
            Some(_) => prefs.output_dir = None,
            None => {}
        }
        Arc::new(PrefsState {
            file,
            prefs: Mutex::new(prefs),
        })
    }
}

impl PrefsState {
    pub fn get(&self) -> Prefs {
        self.prefs.lock().clone()
    }
}

#[tauri::command]
pub fn prefs_get(state: State<'_, Arc<PrefsState>>) -> Prefs {
    state.prefs.lock().clone()
}

#[tauri::command]
pub fn prefs_set(
    state: State<'_, Arc<PrefsState>>,
    grants: State<'_, Arc<Grants>>,
    prefs: Prefs,
) -> CmdResult<Prefs> {
    let mut prefs = prefs;
    if let Some(d) = &prefs.output_dir {
        prefs.output_dir = Some(grants.check(d)?);
    }
    if prefs
        .language
        .as_deref()
        .is_some_and(|l| !["fr", "en"].contains(&l))
    {
        return Err(Error::InvalidOptions("langue non prise en charge".into()).into());
    }
    let text = serde_json::to_string_pretty(&prefs)
        .map_err(|e| CmdError::from(Error::Internal(e.to_string())))?;
    if let Some(dir) = state.file.parent() {
        std::fs::create_dir_all(dir).map_err(|e| CmdError::from(Error::io(dir, e)))?;
    }
    std::fs::write(&state.file, text).map_err(|e| CmdError::from(Error::io(&state.file, e)))?;
    *state.prefs.lock() = prefs.clone();
    Ok(prefs)
}
