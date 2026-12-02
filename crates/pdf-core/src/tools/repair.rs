//! Réparer : qpdf reconstruit la table xref et récupère les objets
//! lisibles. Le rapport indique ce qui a été récupéré ou perdu.

use serde::{Deserialize, Serialize};

use super::common::{file_name, scratch_pdf};
use crate::error::Result;
use crate::qpdf;
use crate::secret::Password;
use crate::tool::{Category, InputFile, InputMode, Produced, RunContext, Tool, ToolMeta};

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct RepairOptions {}

#[derive(Debug, Clone, Serialize)]
pub struct RepairReport {
    /// Le fichier d'origine s'ouvrait sans réparation.
    pub was_readable: bool,
    pub pages_before: Option<usize>,
    pub pages_after: usize,
    /// Messages de qpdf (réparations, objets ignorés).
    pub messages: Vec<String>,
}

pub struct Repair;

fn pages_strict(path: &std::path::Path, password: Option<&str>) -> Option<usize> {
    let opts = lopdf::LoadOptions {
        password: password.map(str::to_owned),
        strict: true,
        ..Default::default()
    };
    lopdf::Document::load_with_options(path, opts)
        .ok()
        .map(|d| d.get_pages().len())
}

impl Tool for Repair {
    type Options = RepairOptions;

    fn meta(&self) -> ToolMeta {
        ToolMeta {
            id: "repair",
            category: Category::Optimize,
            input_mode: InputMode::PerFile,
            accepts: &["pdf"],
            default_suffix: "_repare",
            path_options: &[],
        }
    }

    fn run(
        &self,
        inputs: &[InputFile],
        _: &RepairOptions,
        ctx: &RunContext<'_>,
    ) -> Result<Vec<Produced>> {
        let mut out = Vec::new();
        for input in inputs {
            ctx.cancel.check()?;
            let password = input.password.as_ref().map(Password::expose);
            let before = pages_strict(&input.path, password);
            let dest = scratch_pdf(ctx);
            let mut args = vec![qpdf::path_arg(&input.path)];
            args.extend(qpdf::password_args(password));
            // Sortie normalisée : objets regroupés, flux recompressés.
            args.extend([
                "--object-streams=generate".to_owned(),
                "--compress-streams=y".to_owned(),
                qpdf::path_arg(&dest),
            ]);
            let run = qpdf::run(&zeroize::Zeroizing::new(args))?;
            let after = lopdf::Document::load_with_options(
                &dest,
                lopdf::LoadOptions {
                    password: password.map(str::to_owned),
                    ..Default::default()
                },
            )
            .map(|d| d.get_pages().len())
            .unwrap_or(0);
            let report = RepairReport {
                was_readable: before.is_some() && run.warnings.is_empty(),
                pages_before: before,
                pages_after: after,
                messages: run.warnings,
            };
            // qpdf conserve le chiffrement d'origine.
            out.push(Produced {
                path: dest,
                file_name: file_name(&input.path),
                warnings: vec![],
                report: serde_json::to_value(&report).ok(),
            });
        }
        Ok(out)
    }
}
