//! Commandes exposées à l'interface.

use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use pdf_core::document::{self, PdfInfo};
use pdf_core::error::ErrorPayload;
use pdf_core::jobs::{JobEvent, JobId, JobRequest};
use pdf_core::output::OutputSettings;
use pdf_core::tool::ToolMeta;
use pdf_core::{tools, Error, InputFile};
use serde::Serialize;
use tauri::{AppHandle, Emitter, State};

use crate::sidecars::SidecarStatus;
use crate::state::AppState;

/// Erreur renvoyée à l'interface : `{ code, message }`.
#[derive(Debug, Serialize)]
pub struct CmdError(ErrorPayload);

impl From<Error> for CmdError {
    fn from(e: Error) -> Self {
        CmdError(ErrorPayload::from(&e))
    }
}

type CmdResult<T> = Result<T, CmdError>;

pub const JOB_EVENT: &str = "job-event";

/// Taille maximale d'un bloc lu par `read_pdf_range` (8 Mo).
const MAX_CHUNK: u32 = 8 * 1024 * 1024;

#[derive(Serialize)]
pub struct ToolInfo {
    #[serde(flatten)]
    meta: ToolMeta,
    default_options: serde_json::Value,
}

#[tauri::command]
pub fn list_tools() -> Vec<ToolInfo> {
    tools::registry()
        .into_iter()
        .map(|t| ToolInfo {
            meta: t.meta(),
            default_options: t.default_options(),
        })
        .collect()
}

#[tauri::command]
pub fn sidecar_status(state: State<'_, AppState>) -> Vec<SidecarStatus> {
    state.sidecars.clone()
}

#[tauri::command]
pub async fn inspect_pdf(input: InputFile) -> CmdResult<PdfInfo> {
    tauri::async_runtime::spawn_blocking(move || document::inspect(&input))
        .await
        .map_err(|e| Error::Internal(e.to_string()))?
        .map_err(Into::into)
}

#[tauri::command]
pub fn submit_job(
    app: AppHandle,
    state: State<'_, AppState>,
    tool_id: String,
    inputs: Vec<InputFile>,
    options: serde_json::Value,
    output: OutputSettings,
) -> CmdResult<JobId> {
    let tool = tools::find(&tool_id).ok_or(Error::UnknownTool(tool_id))?;
    let sink = Arc::new(move |event: JobEvent| {
        if let Err(e) = app.emit(JOB_EVENT, &event) {
            tracing::warn!("événement de tâche non transmis : {e}");
        }
    });
    let queue = state.queue()?;
    let id = queue.submit(
        JobRequest {
            tool,
            inputs,
            options,
            output,
        },
        sink,
    )?;
    Ok(id)
}

#[tauri::command]
pub fn cancel_job(state: State<'_, AppState>, job: JobId) -> CmdResult<bool> {
    Ok(state.queue()?.cancel(job))
}

fn ensure_pdf_path(path: &Path) -> Result<(), Error> {
    let is_pdf = path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("pdf"));
    if !is_pdf || !path.is_file() {
        return Err(Error::MalformedPdf {
            path: path.to_path_buf(),
            detail: "fichier PDF attendu".into(),
        });
    }
    Ok(())
}

#[tauri::command]
pub fn pdf_size(path: PathBuf) -> CmdResult<u64> {
    ensure_pdf_path(&path)?;
    let meta = std::fs::metadata(&path).map_err(|e| Error::io(&path, e))?;
    Ok(meta.len())
}

/// Lecture par blocs, pour que la visionneuse (pdf.js) ne charge jamais un
/// gros fichier en entier en mémoire.
#[tauri::command]
pub async fn read_pdf_range(
    path: PathBuf,
    offset: u64,
    length: u32,
) -> CmdResult<tauri::ipc::Response> {
    ensure_pdf_path(&path)?;
    let length = length.min(MAX_CHUNK);
    let bytes = tauri::async_runtime::spawn_blocking(move || -> Result<Vec<u8>, Error> {
        let mut f = File::open(&path).map_err(|e| Error::io(&path, e))?;
        f.seek(SeekFrom::Start(offset))
            .map_err(|e| Error::io(&path, e))?;
        let mut buf = Vec::with_capacity(length as usize);
        f.take(u64::from(length))
            .read_to_end(&mut buf)
            .map_err(|e| Error::io(&path, e))?;
        Ok(buf)
    })
    .await
    .map_err(|e| Error::Internal(e.to_string()))??;
    Ok(tauri::ipc::Response::new(bytes))
}

#[tauri::command]
pub fn reveal_in_folder(app: AppHandle, path: PathBuf) -> CmdResult<()> {
    use tauri_plugin_opener::OpenerExt;
    app.opener()
        .reveal_item_in_dir(&path)
        .map_err(|e| Error::Internal(e.to_string()).into())
}
