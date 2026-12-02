//! Flux de travail : une suite d'outils exécutés l'un après l'autre, les
//! fichiers produits par une étape devenant les entrées de la suivante.
//!
//! Un flux est lui-même un outil (`workflow`) : la file de tâches, la CLI
//! (`laboitepdf run flux.json *.pdf`) et l'interface l'exécutent comme les
//! autres. Format JSON :
//!
//! ```json
//! { "name": "Archiver", "steps": [
//!     { "tool": "merge", "options": {} },
//!     { "tool": "compress", "options": { "level": "recommended" } } ] }
//! ```
//!
//! Une étape « par fichier » traite chaque fichier courant séparément ;
//! une étape « tous ensemble » (fusion) les réunit. Un flux qui contient
//! une telle étape traite le lot d'un bloc.

use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};
use crate::progress::Progress;
use crate::tool::{Category, InputFile, InputMode, Produced, RunContext, Tool, ToolMeta};
use crate::tools;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Step {
    pub tool: String,
    #[serde(default)]
    pub options: serde_json::Value,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct WorkflowOptions {
    pub name: String,
    pub steps: Vec<Step>,
}

/// Version du format, pour les fichiers exportés.
pub const FORMAT_VERSION: u32 = 1;

/// Fichier `.json` d'un flux exporté.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorkflowFile {
    #[serde(default = "version")]
    pub version: u32,
    #[serde(flatten)]
    pub workflow: WorkflowOptions,
}

fn version() -> u32 {
    FORMAT_VERSION
}

impl WorkflowFile {
    pub fn parse(json: &str) -> Result<WorkflowOptions> {
        let f: WorkflowFile = serde_json::from_str(json)
            .map_err(|e| Error::InvalidOptions(format!("flux illisible : {e}")))?;
        if f.version > FORMAT_VERSION {
            return Err(Error::InvalidOptions(format!(
                "flux créé par une version plus récente (format {})",
                f.version
            )));
        }
        Workflow.validate(&f.workflow)?;
        Ok(f.workflow)
    }

    pub fn to_json(w: &WorkflowOptions) -> String {
        serde_json::to_string_pretty(&WorkflowFile {
            version: FORMAT_VERSION,
            workflow: w.clone(),
        })
        .unwrap_or_default()
    }
}

pub struct Workflow;

/// Le flux traite-t-il le lot d'un bloc ?
pub fn input_mode(o: &WorkflowOptions) -> InputMode {
    let all = o
        .steps
        .iter()
        .any(|s| tools::find(&s.tool).is_some_and(|t| t.meta().input_mode == InputMode::All));
    if all {
        InputMode::All
    } else {
        InputMode::PerFile
    }
}

/// Progression d'une étape ramenée à celle du flux.
struct StepProgress<'a> {
    inner: &'a dyn Progress,
    step: u64,
    steps: u64,
}

impl Progress for StepProgress<'_> {
    fn report(&self, done: u64, total: u64) {
        let total = total.max(1);
        let scale = 1000;
        self.inner.report(
            self.step * scale + done.min(total) * scale / total,
            self.steps * scale,
        );
    }
}

impl Tool for Workflow {
    type Options = WorkflowOptions;

    fn meta(&self) -> ToolMeta {
        // Le mode réel dépend des étapes : la file de tâches le lit via
        // `input_mode` (voir `jobs`).
        ToolMeta {
            id: "workflow",
            category: Category::Workflow,
            input_mode: InputMode::PerFile,
            accepts: &["pdf"],
            default_suffix: "_traite",
            path_options: &[],
        }
    }

    fn validate(&self, o: &WorkflowOptions) -> Result<()> {
        if o.steps.is_empty() {
            return Err(Error::InvalidOptions("le flux n'a aucune étape".into()));
        }
        if o.steps.len() > 50 {
            return Err(Error::InvalidOptions("50 étapes au plus".into()));
        }
        for (i, s) in o.steps.iter().enumerate() {
            if s.tool == "workflow" {
                return Err(Error::InvalidOptions(
                    "un flux ne peut pas contenir un flux".into(),
                ));
            }
            let tool = tools::find(&s.tool).ok_or_else(|| Error::UnknownTool(s.tool.clone()))?;
            tool.check_options(&s.options).map_err(|e| {
                Error::InvalidOptions(format!("étape {} ({}) : {e}", i + 1, s.tool))
            })?;
            // Seule la première étape reçoit autre chose que des PDF.
            if i > 0 && !tool.meta().accepts.contains(&"pdf") {
                return Err(Error::InvalidOptions(format!(
                    "étape {} ({}) : n'accepte pas de PDF en entrée",
                    i + 1,
                    s.tool
                )));
            }
        }
        Ok(())
    }

    fn run(
        &self,
        inputs: &[InputFile],
        o: &WorkflowOptions,
        ctx: &RunContext<'_>,
    ) -> Result<Vec<Produced>> {
        let mut current: Vec<Produced> = Vec::new();
        let mut files: Vec<InputFile> = inputs.to_vec();
        let mut warnings: Vec<String> = Vec::new();
        let steps = o.steps.len() as u64;
        for (i, step) in o.steps.iter().enumerate() {
            ctx.cancel.check()?;
            let tool =
                tools::find(&step.tool).ok_or_else(|| Error::UnknownTool(step.tool.clone()))?;
            let meta = tool.meta();
            // Les sorties non PDF (images, texte) d'une étape intermédiaire
            // ne peuvent pas continuer le flux.
            if i > 0 {
                files.retain(|f| {
                    f.path
                        .extension()
                        .is_some_and(|e| e.eq_ignore_ascii_case("pdf"))
                });
                if files.is_empty() {
                    return Err(Error::InvalidOptions(format!(
                        "étape {} ({}) : aucun PDF à traiter",
                        i + 1,
                        step.tool
                    )));
                }
            }
            let progress = StepProgress {
                inner: ctx.progress,
                step: i as u64,
                steps,
            };
            let step_ctx = RunContext {
                progress: &progress,
                cancel: ctx.cancel,
                scratch: ctx.scratch,
            };
            let groups: Vec<Vec<InputFile>> = match meta.input_mode {
                InputMode::PerFile => files.iter().cloned().map(|f| vec![f]).collect(),
                InputMode::All => vec![files.clone()],
            };
            // Noms : ceux de l'étape précédente, pour garder les noms d'origine.
            let names: Vec<String> = current.iter().map(|p| p.file_name.clone()).collect();
            let mut next = Vec::new();
            for (g, group) in groups.iter().enumerate() {
                // L'erreur garde son code (mot de passe requis, PDF illisible…).
                let mut out = tool.run_json(group, &step.options, &step_ctx).inspect_err(|e| {
                    tracing::warn!(step = i + 1, tool = %step.tool, code = e.code(), "étape de flux en échec");
                })?;
                if meta.input_mode == InputMode::PerFile {
                    if let (Some(name), [single]) = (names.get(g), out.as_mut_slice()) {
                        // Même nom, nouvelle extension éventuelle.
                        let ext = std::path::Path::new(&single.file_name)
                            .extension()
                            .map(|e| e.to_string_lossy().into_owned())
                            .unwrap_or_else(|| "pdf".into());
                        let stem = std::path::Path::new(name)
                            .file_stem()
                            .map(|s| s.to_string_lossy().into_owned())
                            .unwrap_or_else(|| name.clone());
                        single.file_name = format!("{stem}.{ext}");
                    }
                }
                next.extend(out);
            }
            for p in &next {
                for w in &p.warnings {
                    if !warnings.contains(w) {
                        warnings.push(w.clone());
                    }
                }
            }
            files = next.iter().map(|p| InputFile::new(&p.path)).collect();
            current = next;
        }
        for p in &mut current {
            p.warnings.clone_from(&warnings);
        }
        Ok(current)
    }
}
