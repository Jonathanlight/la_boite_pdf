//! Commandes exposées à l'interface. Tout chemin reçu de l'interface est
//! vérifié par la liste blanche (`grants`).

use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use pdf_core::anchors::{self, Anchor};
use pdf_core::document::{self, PdfInfo};
use pdf_core::error::ErrorPayload;
use pdf_core::jobs::{JobEvent, JobId, JobRequest};
use pdf_core::output::OutputSettings;
use pdf_core::tool::ToolMeta;
use pdf_core::vectorize::{self, VectorizeOptions, Vectorized};
use pdf_core::{tools, Error, InputFile};
use serde::Serialize;
use tauri::{AppHandle, Emitter, State};
use tauri_plugin_dialog::DialogExt;

use crate::grants::Grants;
use crate::sidecars::SidecarStatus;
use crate::state::AppState;

/// Erreur renvoyée à l'interface : `{ code, message }`.
#[derive(Debug, Serialize)]
pub struct CmdError(ErrorPayload);

impl CmdError {
    pub fn new(code: &'static str, message: String) -> Self {
        CmdError(ErrorPayload { code, message })
    }
}

impl From<Error> for CmdError {
    fn from(e: Error) -> Self {
        CmdError(ErrorPayload::from(&e))
    }
}

pub type CmdResult<T> = Result<T, CmdError>;

pub const JOB_EVENT: &str = "job-event";

/// Taille maximale d'un bloc lu par `read_pdf_range` (8 Mo).
const MAX_CHUNK: u32 = 8 * 1024 * 1024;

async fn blocking<T: Send + 'static>(
    f: impl FnOnce() -> Result<T, Error> + Send + 'static,
) -> CmdResult<T> {
    tauri::async_runtime::spawn_blocking(f)
        .await
        .map_err(|e| CmdError::from(Error::Internal(e.to_string())))?
        .map_err(CmdError::from)
}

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

// ---------- Choix de fichiers (alimentent la liste blanche) ----------

fn to_paths(files: Option<Vec<tauri_plugin_dialog::FilePath>>) -> Vec<PathBuf> {
    files
        .unwrap_or_default()
        .into_iter()
        .filter_map(|f| f.into_path().ok())
        .collect()
}

#[tauri::command]
pub async fn pick_files(
    app: AppHandle,
    grants: State<'_, Arc<Grants>>,
    extensions: Vec<String>,
    multiple: bool,
) -> CmdResult<Vec<PathBuf>> {
    let exts: Vec<&str> = extensions.iter().map(String::as_str).collect();
    let dialog = app
        .dialog()
        .file()
        .add_filter(extensions.join(", ").to_uppercase(), &exts);
    let picked = if multiple {
        to_paths(dialog.blocking_pick_files())
    } else {
        to_paths(dialog.blocking_pick_file().map(|f| vec![f]))
    };
    grants.grant(picked.iter().cloned());
    Ok(picked)
}

#[tauri::command]
pub async fn pick_folder(
    app: AppHandle,
    grants: State<'_, Arc<Grants>>,
) -> CmdResult<Option<PathBuf>> {
    let picked = to_paths(app.dialog().file().blocking_pick_folder().map(|f| vec![f]));
    grants.grant(picked.iter().cloned());
    Ok(picked.into_iter().next())
}

#[tauri::command]
pub async fn pick_save_path(
    app: AppHandle,
    grants: State<'_, Arc<Grants>>,
    default_name: String,
    extension: String,
) -> CmdResult<Option<PathBuf>> {
    let picked = to_paths(
        app.dialog()
            .file()
            .set_file_name(&default_name)
            .add_filter(extension.to_uppercase(), &[extension.as_str()])
            .blocking_save_file()
            .map(|f| vec![f]),
    );
    // Le fichier n'existe pas encore : on autorise son dossier.
    grants.grant(
        picked
            .iter()
            .filter_map(|p| p.parent().map(Path::to_path_buf)),
    );
    Ok(picked.into_iter().next())
}

#[tauri::command]
pub fn recent_files(grants: State<'_, Arc<Grants>>) -> Vec<PathBuf> {
    grants.recents()
}

#[tauri::command]
pub fn add_recent(grants: State<'_, Arc<Grants>>, path: PathBuf) -> CmdResult<()> {
    let p = grants.check(&path)?;
    grants.add_recent(&p);
    Ok(())
}

// ---------- PDF ----------

fn checked_input(grants: &Grants, mut input: InputFile) -> Result<InputFile, Error> {
    input.path = grants.check(&input.path)?;
    Ok(input)
}

#[tauri::command]
pub async fn inspect_pdf(grants: State<'_, Arc<Grants>>, input: InputFile) -> CmdResult<PdfInfo> {
    let input = checked_input(&grants, input)?;
    blocking(move || document::inspect(&input)).await
}

#[tauri::command]
pub async fn detect_anchors(
    grants: State<'_, Arc<Grants>>,
    input: InputFile,
    page: u32,
) -> CmdResult<Vec<Anchor>> {
    let input = checked_input(&grants, input)?;
    blocking(move || anchors::detect(&input, page)).await
}

/// Zone occupée par le contenu d'une page (rognage automatique).
#[tauri::command]
pub async fn detect_content_box(
    grants: State<'_, Arc<Grants>>,
    input: InputFile,
    page: u32,
) -> CmdResult<Option<[f64; 4]>> {
    let input = checked_input(&grants, input)?;
    blocking(move || pdf_core::raster::content_box(&input, page.saturating_sub(1))).await
}

/// Occurrences des motifs à censurer, pour les montrer avant d'appliquer.
#[tauri::command]
pub async fn find_redactions(
    grants: State<'_, Arc<Grants>>,
    input: InputFile,
    patterns: Vec<tools::redact::Pattern>,
) -> CmdResult<Vec<tools::redact::Match>> {
    let input = checked_input(&grants, input)?;
    blocking(move || tools::redact::find(&input, &patterns)).await
}

/// Différences de texte entre deux PDF (écran Comparer).
#[tauri::command]
pub async fn compare_pdfs(
    grants: State<'_, Arc<Grants>>,
    old: InputFile,
    new: InputFile,
) -> CmdResult<tools::compare::Comparison> {
    let old = checked_input(&grants, old)?;
    let new = checked_input(&grants, new)?;
    blocking(move || tools::compare::compare(&old, &new)).await
}

/// Modèles du serveur Ollama local (uniquement 127.0.0.1). Appelée à
/// l'ouverture d'un outil d'intelligence, si l'utilisateur l'a activé.
#[tauri::command]
pub async fn llm_models(
    prefs: State<'_, Arc<crate::prefs::PrefsState>>,
    port: Option<u16>,
) -> CmdResult<Vec<pdf_core::llm::Model>> {
    if !prefs.get().intelligence {
        return Err(Error::InvalidOptions(
            "intelligence locale désactivée dans les préférences".into(),
        )
        .into());
    }
    let port = port.unwrap_or(pdf_core::llm::DEFAULT_PORT);
    blocking(move || pdf_core::llm::models(port)).await
}

/// Bloc de texte d'une page (assistant IA) : texte, cadre et nature.
#[derive(Debug, Clone, Serialize)]
pub struct TextBlock {
    pub page: u32,
    pub rect: [f64; 4],
    pub size: f64,
    pub heading: bool,
    pub text: String,
}

#[tauri::command]
pub async fn page_blocks(
    grants: State<'_, Arc<Grants>>,
    input: InputFile,
) -> CmdResult<Vec<TextBlock>> {
    let input = checked_input(&grants, input)?;
    blocking(move || {
        let pages = pdf_core::layout::analyze(&input, false)?;
        let mut out = Vec::new();
        for p in pages {
            for (b, f) in p.blocks.iter().zip(&p.frames) {
                let (text, heading) = match b {
                    pdf_core::layout::Block::Heading { text, .. } => (text.clone(), true),
                    pdf_core::layout::Block::Paragraph { spans }
                    | pdf_core::layout::Block::ListItem { spans, .. } => {
                        (spans.iter().map(|s| s.text.as_str()).collect(), false)
                    }
                    _ => continue,
                };
                if !text.trim().is_empty() {
                    out.push(TextBlock {
                        page: p.number,
                        rect: f.rect,
                        size: f.size,
                        heading,
                        text,
                    });
                }
            }
        }
        Ok(out)
    })
    .await
}

/// Enregistre un texte (résultat de l'assistant) à l'emplacement choisi
/// dans le dialogue d'enregistrement.
#[tauri::command]
pub fn save_text(grants: State<'_, Arc<Grants>>, path: PathBuf, text: String) -> CmdResult<()> {
    let parent = path
        .parent()
        .ok_or_else(|| CmdError::from(Error::InvalidOptions("dossier invalide".into())))?;
    let dest = grants
        .check(parent)?
        .join(path.file_name().unwrap_or_default());
    std::fs::write(&dest, text).map_err(|e| CmdError::from(Error::io(&dest, e)))
}

/// Champs de formulaire d'un PDF.
#[tauri::command]
pub async fn list_form_fields(
    grants: State<'_, Arc<Grants>>,
    input: InputFile,
) -> CmdResult<Vec<pdf_core::forms::FieldInfo>> {
    let input = checked_input(&grants, input)?;
    blocking(move || Ok(pdf_core::forms::list_fields(&document::open(&input)?.doc))).await
}

#[tauri::command]
pub async fn vectorize_signature(
    grants: State<'_, Arc<Grants>>,
    path: PathBuf,
    options: VectorizeOptions,
) -> CmdResult<Vectorized> {
    let path = grants.check(&path)?;
    blocking(move || vectorize::vectorize(&path, &options)).await
}

/// Vérifie (et remplace par sa forme canonique) chaque chemin désigné par
/// une clé pointée ; `*` parcourt tous les éléments d'un tableau.
fn check_option_paths(
    grants: &Grants,
    value: &mut serde_json::Value,
    parts: &[&str],
) -> CmdResult<()> {
    let Some((first, rest)) = parts.split_first() else {
        if let Some(p) = value.as_str() {
            let checked = grants.check(Path::new(p))?;
            *value = serde_json::Value::String(checked.to_string_lossy().into_owned());
        }
        return Ok(());
    };
    if *first == "*" {
        if let Some(items) = value.as_array_mut() {
            for item in items {
                check_option_paths(grants, item, rest)?;
            }
        }
    } else if let Some(v) = value.get_mut(*first) {
        check_option_paths(grants, v, rest)?;
    }
    Ok(())
}

/// Remplace chaque référence `{"type":"vault","item":…,"color":…}` par le
/// SVG de la signature (bibliothèque déverrouillée exigée). Le SVG ne
/// transite qu'en mémoire, vers la file de tâches.
fn resolve_vault_refs(
    vault: &crate::vault::VaultState,
    value: &mut serde_json::Value,
) -> CmdResult<()> {
    match value {
        serde_json::Value::Object(map) => {
            if map.get("type").and_then(|t| t.as_str()) == Some("vault") {
                let id = map
                    .get("item")
                    .and_then(|i| i.as_str())
                    .and_then(|i| uuid::Uuid::parse_str(i).ok())
                    .ok_or_else(|| {
                        CmdError::from(Error::InvalidOptions(
                            "signature de la bibliothèque inconnue".into(),
                        ))
                    })?;
                let svg = vault.with(|v| {
                    if v.meta(id).map(|m| m.kind) == Some(sign_vault::ItemKind::Certificate) {
                        return Err(sign_vault::VaultError::NotFound);
                    }
                    let bytes = v.read(id)?;
                    String::from_utf8(bytes.to_vec()).map_err(|_| sign_vault::VaultError::Corrupted)
                })?;
                map.insert("type".into(), "svg".into());
                map.insert("svg".into(), svg.into());
                map.remove("item");
                return Ok(());
            }
            for v in map.values_mut() {
                resolve_vault_refs(vault, v)?;
            }
        }
        serde_json::Value::Array(items) => {
            for v in items {
                resolve_vault_refs(vault, v)?;
            }
        }
        _ => {}
    }
    Ok(())
}

/// Même règle pour les calques d'une signature PAdES.
pub(crate) fn check_placement_paths(
    grants: &Grants,
    placements: &mut [pdf_core::tools::sign::Placement],
) -> CmdResult<()> {
    for p in placements {
        if let pdf_core::tools::sign::Content::Image { path } = &mut p.content {
            *path = grants.check(path)?;
        }
    }
    Ok(())
}

// Commande Tauri : l'état (file, liste blanche, coffre) est injecté.
#[allow(clippy::too_many_arguments)]
#[tauri::command]
pub fn submit_job(
    app: AppHandle,
    state: State<'_, AppState>,
    grants: State<'_, Arc<Grants>>,
    vault: State<'_, Arc<crate::vault::VaultState>>,
    prefs: State<'_, Arc<crate::prefs::PrefsState>>,
    tool_id: String,
    inputs: Vec<InputFile>,
    options: serde_json::Value,
    output: OutputSettings,
) -> CmdResult<JobId> {
    let tool = tools::find(&tool_id).ok_or(Error::UnknownTool(tool_id))?;
    // Intelligence locale : seulement si l'utilisateur l'a activée (flux compris).
    let intelligent = |id: &str| {
        tools::find(id).is_some_and(|t| t.meta().category == pdf_core::tool::Category::Intelligence)
    };
    let in_steps = options
        .get("steps")
        .and_then(|s| s.as_array())
        .is_some_and(|steps| {
            steps.iter().any(|st| {
                st.get("tool")
                    .and_then(|t| t.as_str())
                    .is_some_and(intelligent)
            })
        });
    if (intelligent(tool.meta().id) || (tool.meta().id == "workflow" && in_steps))
        && !prefs.get().intelligence
    {
        return Err(Error::InvalidOptions(
            "intelligence locale désactivée dans les préférences".into(),
        )
        .into());
    }
    // Options qui désignent un fichier (image de filigrane…) : même règle
    // que pour les entrées.
    let mut options = options;
    for key in tool.meta().path_options {
        let parts: Vec<&str> = key.split('.').collect();
        check_option_paths(&grants, &mut options, &parts)?;
    }
    // Flux : chaque étape suit la règle de son outil.
    if tool.meta().id == "workflow" {
        if let Some(steps) = options.get_mut("steps").and_then(|s| s.as_array_mut()) {
            for step in steps {
                let Some(step_tool) = step
                    .get("tool")
                    .and_then(|t| t.as_str())
                    .and_then(tools::find)
                else {
                    continue;
                };
                if let Some(step_options) = step.get_mut("options") {
                    for key in step_tool.meta().path_options {
                        let parts: Vec<&str> = key.split('.').collect();
                        check_option_paths(&grants, step_options, &parts)?;
                    }
                }
            }
        }
    }
    resolve_vault_refs(&vault, &mut options)?;
    let inputs = inputs
        .into_iter()
        .map(|i| checked_input(&grants, i))
        .collect::<Result<Vec<_>, _>>()?;
    if let Some(dir) = &output.dir {
        grants.check(dir)?;
    }
    // Image ouverte dans Signer ou Modifier : sortie à côté de l'image.
    let mut output = output;
    if output.dir.is_none() {
        output.dir = inputs.first().and_then(|i| grants.origin_dir(&i.path));
    }
    let grants = Arc::clone(&grants);
    let sink = Arc::new(move |event: JobEvent| {
        // Les fichiers produits deviennent accessibles (aperçu, dossier).
        if let JobEvent::TaskSucceeded { outputs, .. } = &event {
            grants.grant(outputs.iter().cloned());
        }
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

fn ensure_pdf_path(grants: &Grants, path: &Path) -> Result<PathBuf, Error> {
    let path = grants.check(path)?;
    let is_pdf = path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("pdf"));
    if !is_pdf || !path.is_file() {
        return Err(Error::MalformedPdf {
            path,
            detail: "fichier PDF attendu".into(),
        });
    }
    Ok(path)
}

#[tauri::command]
pub fn pdf_size(grants: State<'_, Arc<Grants>>, path: PathBuf) -> CmdResult<u64> {
    let path = ensure_pdf_path(&grants, &path)?;
    let meta = std::fs::metadata(&path).map_err(|e| Error::io(&path, e))?;
    Ok(meta.len())
}

/// Lecture par blocs, pour que la visionneuse (pdf.js) ne charge jamais un
/// gros fichier en entier en mémoire.
#[tauri::command]
pub async fn read_pdf_range(
    grants: State<'_, Arc<Grants>>,
    path: PathBuf,
    offset: u64,
    length: u32,
) -> CmdResult<tauri::ipc::Response> {
    let path = ensure_pdf_path(&grants, &path)?;
    let length = length.min(MAX_CHUNK);
    let bytes = blocking(move || {
        let mut f = File::open(&path).map_err(|e| Error::io(&path, e))?;
        f.seek(SeekFrom::Start(offset))
            .map_err(|e| Error::io(&path, e))?;
        let mut buf = Vec::with_capacity(length as usize);
        f.take(u64::from(length))
            .read_to_end(&mut buf)
            .map_err(|e| Error::io(&path, e))?;
        Ok(buf)
    })
    .await?;
    Ok(tauri::ipc::Response::new(bytes))
}

/// Aperçu d'une page numérisée après traitements, en JPEG réduit.
#[tauri::command]
pub async fn scan_preview(
    grants: State<'_, Arc<Grants>>,
    path: PathBuf,
    enhance: pdf_core::scan::Enhance,
) -> CmdResult<tauri::ipc::Response> {
    let path = grants.check(&path)?;
    let bytes = blocking(move || tools::scan::preview(&path, &enhance)).await?;
    Ok(tauri::ipc::Response::new(bytes))
}

/// Aperçu d'une image choisie (éditeur), en PNG réduit.
#[tauri::command]
pub async fn image_preview(
    grants: State<'_, Arc<Grants>>,
    path: PathBuf,
) -> CmdResult<tauri::ipc::Response> {
    let path = grants.check(&path)?;
    let png = blocking(move || tools::images_to_pdf::thumbnail_png(&path, 1024)).await?;
    Ok(tauri::ipc::Response::new(png))
}

/// Image ouverte dans Signer ou Modifier : mise en page A4 dans un PDF
/// temporaire (dossier de travail), que l'écran manipule comme un PDF. Le
/// fichier garde le nom de l'image ; il disparaît avec le dossier de travail.
#[tauri::command]
pub async fn image_to_pdf(
    state: State<'_, AppState>,
    grants: State<'_, Arc<Grants>>,
    path: PathBuf,
) -> CmdResult<PathBuf> {
    let path = grants.check(&path)?;
    let dir = state
        .queue()?
        .workspace()
        .join(format!("image-{}", uuid::Uuid::new_v4()));
    let image = path.clone();
    let pdf = blocking(move || tools::images_to_pdf::image_as_pdf(&path, &dir)).await?;
    grants.grant([pdf.clone()]);
    grants.set_origin(&pdf, &image);
    Ok(pdf)
}

#[tauri::command]
pub fn reveal_in_folder(
    app: AppHandle,
    grants: State<'_, Arc<Grants>>,
    path: PathBuf,
) -> CmdResult<()> {
    use tauri_plugin_opener::OpenerExt;
    let path = grants.check(&path)?;
    app.opener()
        .reveal_item_in_dir(&path)
        .map_err(|e| Error::Internal(e.to_string()).into())
}

/// Langues OCR installées (vide si Tesseract est absent).
#[tauri::command]
pub async fn ocr_languages() -> CmdResult<Vec<String>> {
    blocking(|| Ok(pdf_core::tools::ocr::available_languages().unwrap_or_default())).await
}
