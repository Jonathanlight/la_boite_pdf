//! File de tâches en arrière-plan. Une tâche (`Job`) applique un outil à un
//! lot de fichiers. En mode `PerFile`, chaque fichier devient une sous-tâche
//! exécutée en parallèle sur un pool de threads : une erreur sur un fichier
//! n'arrête pas les autres. Les événements remontent par un `EventSink`,
//! que l'app relaie à l'interface et que la CLI lit sur un canal.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Instant;

use parking_lot::Mutex;
use serde::Serialize;
use uuid::Uuid;

use crate::error::{Error, ErrorPayload, Result};
use crate::output::{self, OutputSettings};
use crate::progress::CancelToken;
use crate::tool::{DynTool, InputFile, InputMode, RunContext};
use crate::workspace::TempWorkspace;

pub type JobId = Uuid;

#[derive(Debug, Clone, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum JobEvent {
    /// Une sous-tâche démarre. `task` est l'index du fichier dans le lot
    /// (toujours 0 en mode `All`).
    TaskStarted { job: JobId, task: usize },
    TaskProgress {
        job: JobId,
        task: usize,
        done: u64,
        total: u64,
    },
    TaskSucceeded {
        job: JobId,
        task: usize,
        outputs: Vec<PathBuf>,
        warnings: Vec<String>,
        /// Rapports des outils (un par fichier produit qui en fournit un).
        reports: Vec<serde_json::Value>,
    },
    TaskFailed {
        job: JobId,
        task: usize,
        error: ErrorPayload,
    },
    JobFinished {
        job: JobId,
        succeeded: usize,
        failed: usize,
        cancelled: bool,
        elapsed_ms: u64,
    },
}

pub type EventSink = Arc<dyn Fn(JobEvent) + Send + Sync>;

pub struct JobRequest {
    pub tool: Arc<dyn DynTool>,
    pub inputs: Vec<InputFile>,
    pub options: serde_json::Value,
    pub output: OutputSettings,
}

pub struct JobQueue {
    pool: rayon::ThreadPool,
    workspace: Arc<TempWorkspace>,
    running: Arc<Mutex<HashMap<JobId, CancelToken>>>,
}

impl JobQueue {
    /// `threads = 0` : un thread par cœur logique.
    pub fn new(workspace: TempWorkspace, threads: usize) -> Result<Self> {
        let pool = rayon::ThreadPoolBuilder::new()
            .num_threads(threads)
            .thread_name(|i| format!("laboitepdf-job-{i}"))
            .build()
            .map_err(|e| Error::Internal(e.to_string()))?;
        Ok(JobQueue {
            pool,
            workspace: Arc::new(workspace),
            running: Arc::default(),
        })
    }

    pub fn workspace(&self) -> &Path {
        self.workspace.path()
    }

    /// Valide la requête puis met la tâche en file. Les erreurs renvoyées
    /// ici (options invalides, lot vide) n'émettent aucun événement.
    pub fn submit(&self, req: JobRequest, sink: EventSink) -> Result<JobId> {
        if req.inputs.is_empty() {
            return Err(Error::WrongInputCount {
                expected: "au moins un fichier",
                got: 0,
            });
        }
        req.tool.check_options(&req.options)?;

        let job = Uuid::new_v4();
        let cancel = CancelToken::new();
        self.running.lock().insert(job, cancel.clone());

        let meta = req.tool.meta();
        // Un flux traite le lot d'un bloc s'il contient une fusion.
        let mode = if meta.id == "workflow" {
            serde_json::from_value::<crate::workflow::WorkflowOptions>(req.options.clone())
                .map_or(meta.input_mode, |o| crate::workflow::input_mode(&o))
        } else {
            meta.input_mode
        };
        let groups: Vec<Vec<InputFile>> = match mode {
            InputMode::PerFile => req.inputs.into_iter().map(|i| vec![i]).collect(),
            InputMode::All => vec![req.inputs],
        };

        let shared = Arc::new(JobShared {
            job,
            tool: req.tool,
            options: req.options,
            output: req.output,
            default_suffix: meta.default_suffix,
            cancel,
            sink,
            workspace: Arc::clone(&self.workspace),
            running: Arc::clone(&self.running),
            remaining: AtomicUsize::new(groups.len()),
            succeeded: AtomicUsize::new(0),
            failed: AtomicUsize::new(0),
            started: Instant::now(),
        });

        for (task, inputs) in groups.into_iter().enumerate() {
            let shared = Arc::clone(&shared);
            self.pool.spawn(move || shared.run_task(task, inputs));
        }
        Ok(job)
    }

    /// Demande l'annulation. Les sous-tâches en cours s'arrêtent à leur
    /// prochain point de contrôle ; celles en attente ne démarrent pas.
    pub fn cancel(&self, job: JobId) -> bool {
        match self.running.lock().get(&job) {
            Some(token) => {
                token.cancel();
                true
            }
            None => false,
        }
    }
}

/// Si un fichier produit a perdu le chiffrement de son original (avertissement
/// `output_not_encrypted`), le rechiffre avec le mot de passe fourni et les
/// mêmes permissions. Sans qpdf, l'avertissement est conservé.
fn reprotect(p: &mut crate::tool::Produced, inputs: &[InputFile]) -> Result<()> {
    if !p.warnings.iter().any(|w| w == "output_not_encrypted")
        || !p.path.extension().is_some_and(|e| e == "pdf")
    {
        return Ok(());
    }
    let Some(source) = inputs.iter().find(|i| i.password.is_some()) else {
        return Ok(());
    };
    let Some(password) = source.password.as_ref() else {
        return Ok(());
    };
    if crate::qpdf::locate().is_err() {
        return Ok(());
    }
    let perms = lopdf::Document::load_with_password(&source.path, password.expose())
        .ok()
        .and_then(|d| {
            let enc = d.trailer.get(b"Encrypt").ok()?.clone();
            let dict = match enc {
                lopdf::Object::Reference(id) => d.get_dictionary(id).ok()?.clone(),
                lopdf::Object::Dictionary(dict) => dict,
                _ => return None,
            };
            dict.get(b"P").and_then(lopdf::Object::as_i64).ok()
        })
        .map(crate::qpdf::Permissions::from_p)
        .unwrap_or_default();
    let dest = p.path.with_extension("enc.pdf");
    crate::qpdf::encrypt(
        &p.path,
        None,
        &dest,
        password.expose(),
        password.expose(),
        perms,
    )?;
    let _ = std::fs::remove_file(&p.path);
    p.path = dest;
    p.warnings.retain(|w| w != "output_not_encrypted");
    p.warnings.push("protection_kept".to_owned());
    Ok(())
}

struct JobShared {
    job: JobId,
    tool: Arc<dyn DynTool>,
    options: serde_json::Value,
    output: OutputSettings,
    default_suffix: &'static str,
    cancel: CancelToken,
    sink: EventSink,
    workspace: Arc<TempWorkspace>,
    running: Arc<Mutex<HashMap<JobId, CancelToken>>>,
    remaining: AtomicUsize,
    succeeded: AtomicUsize,
    failed: AtomicUsize,
    started: Instant,
}

impl JobShared {
    fn run_task(&self, task: usize, inputs: Vec<InputFile>) {
        let job = self.job;
        let result = if self.cancel.is_cancelled() {
            Err(Error::Cancelled)
        } else {
            (self.sink)(JobEvent::TaskStarted { job, task });
            self.execute(task, &inputs)
        };

        match result {
            Ok((outputs, warnings, reports)) => {
                self.succeeded.fetch_add(1, Ordering::SeqCst);
                (self.sink)(JobEvent::TaskSucceeded {
                    job,
                    task,
                    outputs,
                    warnings,
                    reports,
                });
            }
            Err(error) => {
                self.failed.fetch_add(1, Ordering::SeqCst);
                tracing::warn!(job = %job, task, code = error.code(), "sous-tâche en échec");
                (self.sink)(JobEvent::TaskFailed {
                    job,
                    task,
                    error: ErrorPayload::from(&error),
                });
            }
        }

        if self.remaining.fetch_sub(1, Ordering::SeqCst) == 1 {
            self.running.lock().remove(&job);
            (self.sink)(JobEvent::JobFinished {
                job,
                succeeded: self.succeeded.load(Ordering::SeqCst),
                failed: self.failed.load(Ordering::SeqCst),
                cancelled: self.cancel.is_cancelled(),
                elapsed_ms: u64::try_from(self.started.elapsed().as_millis()).unwrap_or(u64::MAX),
            });
        }
    }

    fn execute(
        &self,
        task: usize,
        inputs: &[InputFile],
    ) -> Result<(Vec<PathBuf>, Vec<String>, Vec<serde_json::Value>)> {
        let scratch = self.workspace.task_dir(&format!("{}-{task}", self.job))?;
        let job = self.job;
        let sink = Arc::clone(&self.sink);
        let progress = move |done: u64, total: u64| {
            sink(JobEvent::TaskProgress {
                job,
                task,
                done,
                total,
            })
        };
        let ctx = RunContext {
            progress: &progress,
            cancel: &self.cancel,
            scratch: &scratch,
        };
        let result = self
            .tool
            .run_json(inputs, &self.options, &ctx)
            .and_then(|produced| {
                self.cancel.check()?;
                let source_dir = inputs
                    .first()
                    .and_then(|i| i.path.parent())
                    .unwrap_or_else(|| Path::new("."));
                let mut produced = produced;
                // Sortie d'un PDF protégé : on remet la même protection.
                if self.output.keep_protection {
                    for p in produced.iter_mut() {
                        reprotect(p, inputs)?;
                    }
                }
                let reports: Vec<serde_json::Value> =
                    produced.iter().filter_map(|p| p.report.clone()).collect();
                let produced = if self.output.zip && produced.len() > 1 {
                    let stem = inputs
                        .first()
                        .and_then(|i| i.path.file_stem())
                        .map(|s| s.to_string_lossy().into_owned())
                        .unwrap_or_else(|| "documents".into());
                    vec![output::zip_produced(
                        &produced,
                        &scratch,
                        format!("{stem}.zip"),
                    )?]
                } else {
                    produced
                };
                let mut paths = Vec::with_capacity(produced.len());
                let mut warnings = Vec::new();
                for p in &produced {
                    paths.push(output::finalize(
                        p,
                        &self.output,
                        self.default_suffix,
                        source_dir,
                    )?);
                    warnings.extend(p.warnings.iter().cloned());
                }
                warnings.sort();
                warnings.dedup();
                Ok((paths, warnings, reports))
            });
        // Rien ne doit rester dans le dossier de travail après la sous-tâche.
        let _ = std::fs::remove_dir_all(&scratch);
        result
    }
}
