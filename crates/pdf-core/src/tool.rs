use std::path::{Path, PathBuf};

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};
use crate::progress::{CancelToken, Progress};
use crate::secret::Password;
use crate::tools::images_to_pdf::{image_as_pdf, is_image, IMAGE_EXTENSIONS};

/// Fichier d'entrée d'un outil. Le mot de passe n'est jamais sérialisé : un
/// flux de travail exporté en JSON ne peut pas le contenir.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InputFile {
    pub path: PathBuf,
    #[serde(default, skip_serializing)]
    pub password: Option<Password>,
}

impl InputFile {
    pub fn new(path: impl Into<PathBuf>) -> Self {
        InputFile {
            path: path.into(),
            password: None,
        }
    }

    pub fn with_password(mut self, password: Password) -> Self {
        self.password = Some(password);
        self
    }
}

/// Fichier produit par un outil dans son dossier de travail temporaire. C'est
/// la file de tâches (ou la CLI) qui le déplace vers sa destination finale,
/// via [`crate::output::finalize`] : un outil n'écrit jamais à côté de
/// l'original.
#[derive(Debug, Clone, Serialize)]
pub struct Produced {
    /// Emplacement temporaire, dans le dossier de travail.
    pub path: PathBuf,
    /// Nom de fichier proposé, sans suffixe (ex. `contrat.pdf`).
    pub file_name: String,
    /// Codes d'avertissement non bloquants, traduits par l'interface.
    pub warnings: Vec<String>,
    /// Rapport propre à l'outil (tailles avant/après, réparations…).
    pub report: Option<serde_json::Value>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Category {
    Workflow,
    Organize,
    Optimize,
    Convert,
    Edit,
    Security,
    Intelligence,
}

/// Mode de traitement d'un lot.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InputMode {
    /// Chaque fichier est traité indépendamment et en parallèle ; l'échec
    /// d'un fichier n'interrompt pas les autres.
    PerFile,
    /// Tous les fichiers forment une seule exécution (ex. fusion).
    All,
}

#[derive(Debug, Clone, Serialize)]
pub struct ToolMeta {
    /// Identifiant stable : nom de commande dans la CLI, clé dans les flux
    /// de travail et dans les traductions.
    pub id: &'static str,
    pub category: Category,
    pub input_mode: InputMode,
    /// Extensions acceptées, en minuscules et sans point.
    pub accepts: &'static [&'static str],
    /// Suffixe de sortie par défaut (ex. `_pivote`).
    pub default_suffix: &'static str,
    /// Options (clés de premier niveau) qui désignent un fichier à lire :
    /// l'app les vérifie avec sa liste blanche avant la mise en file.
    pub path_options: &'static [&'static str],
}

/// Contexte d'exécution transmis à un outil.
pub struct RunContext<'a> {
    pub progress: &'a dyn Progress,
    pub cancel: &'a CancelToken,
    /// Dossier temporaire propre à cette exécution, purgé ensuite.
    pub scratch: &'a Path,
}

/// Contrat commun à tous les outils. Les options sont sérialisables en JSON :
/// c'est ce qui permet la CLI et les flux de travail.
pub trait Tool: Send + Sync + 'static {
    type Options: Serialize + DeserializeOwned + Default + Send + Sync;

    fn meta(&self) -> ToolMeta;

    /// Vérifications d'options indépendantes des fichiers, faites avant de
    /// mettre la tâche en file.
    fn validate(&self, _options: &Self::Options) -> Result<()> {
        Ok(())
    }

    fn run(
        &self,
        inputs: &[InputFile],
        options: &Self::Options,
        ctx: &RunContext<'_>,
    ) -> Result<Vec<Produced>>;
}

/// Version « effacée » de [`Tool`], manipulable par la file de tâches, la CLI
/// et les flux de travail sans connaître le type des options.
pub trait DynTool: Send + Sync {
    fn meta(&self) -> ToolMeta;
    fn default_options(&self) -> serde_json::Value;
    /// Désérialise et valide les options. Appelé avant la mise en file.
    fn check_options(&self, options: &serde_json::Value) -> Result<()>;
    fn run_json(
        &self,
        inputs: &[InputFile],
        options: &serde_json::Value,
        ctx: &RunContext<'_>,
    ) -> Result<Vec<Produced>>;
}

/// Outil qui travaille sur des PDF mais accepte aussi des images.
fn takes_images(meta: &ToolMeta) -> bool {
    meta.accepts.contains(&"pdf") && meta.accepts.iter().any(|e| IMAGE_EXTENSIONS.contains(e))
}

fn parse_options<T: Tool>(tool: &T, options: &serde_json::Value) -> Result<T::Options> {
    let parsed: T::Options = if options.is_null() {
        T::Options::default()
    } else {
        serde_json::from_value(options.clone()).map_err(|e| Error::InvalidOptions(e.to_string()))?
    };
    tool.validate(&parsed)?;
    Ok(parsed)
}

impl<T: Tool> DynTool for T {
    fn meta(&self) -> ToolMeta {
        Tool::meta(self)
    }

    fn default_options(&self) -> serde_json::Value {
        serde_json::to_value(T::Options::default()).unwrap_or(serde_json::Value::Null)
    }

    fn check_options(&self, options: &serde_json::Value) -> Result<()> {
        parse_options(self, options).map(|_| ())
    }

    fn run_json(
        &self,
        inputs: &[InputFile],
        options: &serde_json::Value,
        ctx: &RunContext<'_>,
    ) -> Result<Vec<Produced>> {
        let opts = parse_options(self, options)?;
        if !takes_images(&Tool::meta(self)) || !inputs.iter().any(|i| is_image(&i.path)) {
            return self.run(inputs, &opts, ctx);
        }
        // Outil PDF qui accepte aussi les images : chacune devient d'abord
        // un PDF d'une page, dans un sous-dossier du dossier de travail.
        let mut converted = Vec::with_capacity(inputs.len());
        for (n, input) in inputs.iter().enumerate() {
            ctx.cancel.check()?;
            if is_image(&input.path) {
                let dir = ctx.scratch.join(format!("image-{n}"));
                converted.push(InputFile::new(image_as_pdf(&input.path, &dir)?));
            } else {
                converted.push(input.clone());
            }
        }
        self.run(&converted, &opts, ctx)
    }
}
