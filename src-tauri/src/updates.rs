//! Mises à jour de l'application (paquets signés, publiés sur GitHub).
//! Aucune connexion par défaut : la recherche n'a lieu qu'au démarrage si
//! l'utilisateur l'a activée, ou quand il clique « Rechercher ».
//! Les versions de développement (sans clé publique) n'ont pas de mise à
//! jour : le module répond « indisponible ».

use std::sync::Arc;

use pdf_core::Error;
use serde::Serialize;
use tauri::{AppHandle, Emitter, Runtime};
use tauri_plugin_updater::UpdaterExt;

use crate::commands::{CmdError, CmdResult};

pub const UPDATE_EVENT: &str = "update-available";

#[derive(Debug, Clone, Serialize)]
pub struct UpdateInfo {
    pub version: String,
    pub notes: Option<String>,
}

/// Le build contient-il une clé de vérification des mises à jour ?
pub fn configured<R: Runtime>(app: &AppHandle<R>) -> bool {
    app.config()
        .plugins
        .0
        .get("updater")
        .and_then(|u| u.get("pubkey"))
        .and_then(|k| k.as_str())
        .is_some_and(|k| !k.is_empty())
}

fn unavailable() -> CmdError {
    CmdError::new(
        "update_unavailable",
        "mises à jour indisponibles pour cette version".into(),
    )
}

async fn find(app: &AppHandle) -> CmdResult<Option<tauri_plugin_updater::Update>> {
    if !configured(app) {
        return Err(unavailable());
    }
    let updater = app
        .updater()
        .map_err(|e| CmdError::from(Error::Internal(e.to_string())))?;
    updater
        .check()
        .await
        .map_err(|e| CmdError::new("network", e.to_string()))
}

#[tauri::command]
pub async fn update_check(app: AppHandle) -> CmdResult<Option<UpdateInfo>> {
    Ok(find(&app).await?.map(|u| UpdateInfo {
        version: u.version.clone(),
        notes: u.body.clone(),
    }))
}

/// Télécharge, vérifie la signature, installe puis relance l'app.
#[tauri::command]
pub async fn update_install(app: AppHandle) -> CmdResult<()> {
    let Some(update) = find(&app).await? else {
        return Ok(());
    };
    update
        .download_and_install(|_, _| {}, || {})
        .await
        .map_err(|e| CmdError::new("network", e.to_string()))?;
    app.restart();
}

/// Recherche au démarrage, si l'utilisateur l'a activée.
pub fn check_on_startup(app: &AppHandle, prefs: &Arc<crate::prefs::PrefsState>) {
    if !prefs.get().auto_update || !configured(app) {
        return;
    }
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        match find(&app).await {
            Ok(Some(u)) => {
                let _ = app.emit(
                    UPDATE_EVENT,
                    UpdateInfo {
                        version: u.version.clone(),
                        notes: u.body.clone(),
                    },
                );
            }
            Ok(None) => {}
            Err(e) => tracing::info!(
                "recherche de mise à jour : {}",
                serde_json::to_string(&e).unwrap_or_default()
            ),
        }
    });
}
