//! Flux de travail enregistrés (fichier JSON dans le dossier de données),
//! import et export, et dossiers surveillés : chaque nouveau PDF déposé
//! dans le dossier passe par le flux, les résultats vont dans un
//! sous-dossier.
//!
//! Les flux ne contiennent jamais de signature en clair : une étape
//! « Signer » référence la bibliothèque par identifiant (résolue au
//! lancement, bibliothèque déverrouillée).

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use parking_lot::Mutex;
use pdf_core::jobs::{JobEvent, JobRequest};
use pdf_core::output::OutputSettings;
use pdf_core::workflow::{WorkflowFile, WorkflowOptions};
use pdf_core::{tools, Error, InputFile, Tool as _};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, State};
use uuid::Uuid;

use crate::commands::{CmdError, CmdResult};
use crate::grants::Grants;
use crate::state::AppState;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SavedWorkflow {
    pub id: Uuid,
    #[serde(flatten)]
    pub workflow: WorkflowOptions,
    pub updated_at: u64,
}

pub struct WorkflowStore {
    file: PathBuf,
    items: Mutex<Vec<SavedWorkflow>>,
    watches: Mutex<HashMap<Uuid, Arc<std::sync::atomic::AtomicBool>>>,
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

impl WorkflowStore {
    pub fn new(data_dir: &Path) -> Arc<Self> {
        let file = data_dir.join("workflows.json");
        let items = std::fs::read_to_string(&file)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();
        Arc::new(WorkflowStore {
            file,
            items: Mutex::new(items),
            watches: Mutex::new(HashMap::new()),
        })
    }

    fn persist(&self, items: &[SavedWorkflow]) -> Result<(), Error> {
        if let Some(dir) = self.file.parent() {
            std::fs::create_dir_all(dir).map_err(|e| Error::io(dir, e))?;
        }
        let tmp = self.file.with_extension("json.tmp");
        let text =
            serde_json::to_string_pretty(items).map_err(|e| Error::Internal(e.to_string()))?;
        std::fs::write(&tmp, text).map_err(|e| Error::io(&tmp, e))?;
        std::fs::rename(&tmp, &self.file).map_err(|e| Error::io(&self.file, e))
    }
}

/// Une étape « Signer » ou « Modifier » ne doit pas emporter de SVG de la
/// bibliothèque : seules les références sont enregistrées.
fn ensure_no_inline_signature(w: &WorkflowOptions) -> Result<(), Error> {
    let text = serde_json::to_string(w).unwrap_or_default();
    if w.steps.iter().any(|s| s.tool == "sign") && text.contains("\"type\":\"svg\"") {
        return Err(Error::InvalidOptions(
            "une signature doit venir de la bibliothèque (référence), pas être copiée dans le flux"
                .into(),
        ));
    }
    Ok(())
}

#[tauri::command]
pub fn workflow_list(store: State<'_, Arc<WorkflowStore>>) -> Vec<SavedWorkflow> {
    let mut items = store.items.lock().clone();
    items.sort_by(|a, b| {
        a.workflow
            .name
            .to_lowercase()
            .cmp(&b.workflow.name.to_lowercase())
    });
    items
}

#[tauri::command]
pub fn workflow_save(
    store: State<'_, Arc<WorkflowStore>>,
    id: Option<Uuid>,
    workflow: WorkflowOptions,
) -> CmdResult<SavedWorkflow> {
    pdf_core::workflow::Workflow.validate(&workflow)?;
    ensure_no_inline_signature(&workflow)?;
    if workflow.name.trim().is_empty() || workflow.name.chars().count() > 80 {
        return Err(Error::InvalidOptions("nom du flux : 1 à 80 caractères".into()).into());
    }
    let mut items = store.items.lock();
    let saved = SavedWorkflow {
        id: id.unwrap_or_else(Uuid::new_v4),
        workflow,
        updated_at: now(),
    };
    match items.iter_mut().find(|w| w.id == saved.id) {
        Some(w) => *w = saved.clone(),
        None => items.push(saved.clone()),
    }
    store.persist(&items)?;
    Ok(saved)
}

#[tauri::command]
pub fn workflow_delete(store: State<'_, Arc<WorkflowStore>>, id: Uuid) -> CmdResult<()> {
    if let Some(flag) = store.watches.lock().remove(&id) {
        flag.store(false, std::sync::atomic::Ordering::SeqCst);
    }
    let mut items = store.items.lock();
    items.retain(|w| w.id != id);
    store.persist(&items)?;
    Ok(())
}

/// Exporte un flux en JSON (chemin choisi par le dialogue d'enregistrement).
#[tauri::command]
pub fn workflow_export(
    store: State<'_, Arc<WorkflowStore>>,
    grants: State<'_, Arc<Grants>>,
    id: Uuid,
    path: PathBuf,
) -> CmdResult<()> {
    // Le fichier n'existe pas encore : son dossier doit être autorisé.
    let parent = path
        .parent()
        .ok_or_else(|| CmdError::from(Error::InvalidOptions("dossier invalide".into())))?;
    let path = grants
        .check(parent)?
        .join(path.file_name().unwrap_or_default());
    let w = store
        .items
        .lock()
        .iter()
        .find(|w| w.id == id)
        .cloned()
        .ok_or_else(|| CmdError::from(Error::InvalidOptions("flux introuvable".into())))?;
    std::fs::write(&path, WorkflowFile::to_json(&w.workflow))
        .map_err(|e| CmdError::from(Error::io(&path, e)))
}

/// Importe un flux JSON ; il est validé puis enregistré sous un nouvel identifiant.
#[tauri::command]
pub fn workflow_import(
    store: State<'_, Arc<WorkflowStore>>,
    grants: State<'_, Arc<Grants>>,
    path: PathBuf,
) -> CmdResult<SavedWorkflow> {
    let path = grants.check(&path)?;
    let meta = std::fs::metadata(&path).map_err(|e| CmdError::from(Error::io(&path, e)))?;
    if meta.len() > 1024 * 1024 {
        return Err(Error::InvalidOptions("fichier de flux trop volumineux".into()).into());
    }
    let text = std::fs::read_to_string(&path).map_err(|e| CmdError::from(Error::io(&path, e)))?;
    let workflow = WorkflowFile::parse(&text)?;
    ensure_no_inline_signature(&workflow)?;
    workflow_save(store, None, workflow)
}

#[derive(Debug, Clone, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum WatchEvent {
    Processed {
        workflow: Uuid,
        file: PathBuf,
        outputs: Vec<PathBuf>,
    },
    Failed {
        workflow: Uuid,
        file: PathBuf,
        message: String,
    },
}

pub const WATCH_EVENT: &str = "watch-event";

/// Surveille un dossier : tout nouveau PDF stable (taille inchangée entre
/// deux passages) passe par le flux ; les résultats vont dans `traités/`.
/// Les fichiers déjà présents au démarrage sont ignorés.
#[tauri::command]
pub fn workflow_watch_start(
    app: AppHandle,
    store: State<'_, Arc<WorkflowStore>>,
    state: State<'_, AppState>,
    grants: State<'_, Arc<Grants>>,
    id: Uuid,
    folder: PathBuf,
) -> CmdResult<PathBuf> {
    let folder = grants.check(&folder)?;
    if !folder.is_dir() {
        return Err(Error::InvalidOptions("dossier introuvable".into()).into());
    }
    let w = store
        .items
        .lock()
        .iter()
        .find(|w| w.id == id)
        .cloned()
        .ok_or_else(|| CmdError::from(Error::InvalidOptions("flux introuvable".into())))?;
    if w.workflow.steps.iter().any(|s| {
        serde_json::to_string(&s.options)
            .unwrap_or_default()
            .contains("\"type\":\"vault\"")
    }) {
        return Err(Error::InvalidOptions("un flux avec signature ne peut pas surveiller un dossier : la bibliothèque doit être déverrouillée à chaque lancement".into()).into());
    }
    let out_dir = folder.join("traités");
    std::fs::create_dir_all(&out_dir).map_err(|e| CmdError::from(Error::io(&out_dir, e)))?;
    grants.grant([out_dir.clone()]);
    let flag = Arc::new(std::sync::atomic::AtomicBool::new(true));
    if let Some(old) = store.watches.lock().insert(id, Arc::clone(&flag)) {
        old.store(false, std::sync::atomic::Ordering::SeqCst);
    }
    let queue = state.queue()?;
    let tool = tools::find("workflow")
        .ok_or_else(|| CmdError::from(Error::UnknownTool("workflow".into())))?;
    let options = serde_json::to_value(&w.workflow)
        .map_err(|e| CmdError::from(Error::Internal(e.to_string())))?;
    let grants = Arc::clone(&grants);
    let target = out_dir.clone();
    std::thread::spawn(move || {
        let list = |dir: &Path| -> HashMap<PathBuf, u64> {
            std::fs::read_dir(dir)
                .map(|rd| {
                    rd.filter_map(Result::ok)
                        .filter(|e| {
                            e.path()
                                .extension()
                                .is_some_and(|x| x.eq_ignore_ascii_case("pdf"))
                        })
                        .filter_map(|e| Some((e.path(), e.metadata().ok()?.len())))
                        .collect()
                })
                .unwrap_or_default()
        };
        let mut seen: HashSet<PathBuf> = list(&folder).into_keys().collect();
        let mut sizes: HashMap<PathBuf, u64> = HashMap::new();
        while flag.load(std::sync::atomic::Ordering::SeqCst) {
            std::thread::sleep(Duration::from_secs(3));
            for (path, size) in list(&folder) {
                if seen.contains(&path) {
                    continue;
                }
                // Fichier encore en cours de copie : on attend qu'il se stabilise.
                if sizes.insert(path.clone(), size) != Some(size) {
                    continue;
                }
                seen.insert(path.clone());
                sizes.remove(&path);
                grants.grant([path.clone()]);
                let app = app.clone();
                let (wid, file) = (id, path.clone());
                let grants2 = Arc::clone(&grants);
                let sink = Arc::new(move |e: JobEvent| {
                    let event = match e {
                        JobEvent::TaskSucceeded { outputs, .. } => {
                            grants2.grant(outputs.iter().cloned());
                            Some(WatchEvent::Processed {
                                workflow: wid,
                                file: file.clone(),
                                outputs,
                            })
                        }
                        JobEvent::TaskFailed { error, .. } => Some(WatchEvent::Failed {
                            workflow: wid,
                            file: file.clone(),
                            message: error.message,
                        }),
                        _ => None,
                    };
                    if let Some(ev) = event {
                        let _ = app.emit(WATCH_EVENT, ev);
                    }
                });
                let request = JobRequest {
                    tool: Arc::clone(&tool),
                    inputs: vec![InputFile::new(&path)],
                    options: options.clone(),
                    output: OutputSettings {
                        dir: Some(target.clone()),
                        suffix: None,
                        zip: false,
                        keep_protection: true,
                    },
                };
                if let Err(e) = queue.submit(request, sink) {
                    tracing::warn!("dossier surveillé : {e}");
                }
            }
        }
    });
    Ok(out_dir)
}

#[tauri::command]
pub fn workflow_watch_stop(store: State<'_, Arc<WorkflowStore>>, id: Uuid) -> bool {
    store.watches.lock().remove(&id).is_some_and(|f| {
        f.store(false, std::sync::atomic::Ordering::SeqCst);
        true
    })
}

#[tauri::command]
pub fn workflow_watching(store: State<'_, Arc<WorkflowStore>>) -> Vec<Uuid> {
    store.watches.lock().keys().copied().collect()
}
