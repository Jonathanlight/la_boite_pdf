//! Fusionner : plusieurs PDF en un seul, dans l'ordre des entrées.

use serde::{Deserialize, Serialize};

use super::common::{file_name, open_all, page_count, produce, stem};
use crate::assemble::{all_pages, assemble, AssembleOptions, SourceBookmark};
use crate::error::{Error, Result};
use crate::tool::{Category, InputFile, InputMode, Produced, RunContext, Tool, ToolMeta};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct MergeOptions {
    /// Un signet par fichier, avec ses signets d'origine en dessous.
    pub bookmarks: bool,
    /// Rotation supplémentaire par fichier (degrés, multiple de 90), dans
    /// l'ordre des entrées. Absente : 0.
    pub rotations: Vec<i64>,
}

impl Default for MergeOptions {
    fn default() -> Self {
        MergeOptions {
            bookmarks: true,
            rotations: vec![],
        }
    }
}

pub struct Merge;

impl Tool for Merge {
    type Options = MergeOptions;

    fn meta(&self) -> ToolMeta {
        ToolMeta {
            id: "merge",
            category: Category::Organize,
            input_mode: InputMode::All,
            accepts: super::images_to_pdf::PDF_OR_IMAGES,
            default_suffix: "_fusion",
            path_options: &[],
        }
    }

    fn validate(&self, o: &MergeOptions) -> Result<()> {
        if o.rotations.iter().any(|r| r.rem_euclid(90) != 0) {
            return Err(Error::InvalidOptions(
                "rotation : multiple de 90° attendu".into(),
            ));
        }
        Ok(())
    }

    fn run(
        &self,
        inputs: &[InputFile],
        o: &MergeOptions,
        ctx: &RunContext<'_>,
    ) -> Result<Vec<Produced>> {
        if inputs.len() < 2 {
            return Err(Error::WrongInputCount {
                expected: "au moins deux fichiers",
                got: inputs.len(),
            });
        }
        let (docs, warnings) = open_all(inputs)?;
        ctx.cancel.check()?;
        let mut plan = Vec::new();
        let mut bookmarks = Vec::new();
        for (i, doc) in docs.iter().enumerate() {
            let rotate = o.rotations.get(i).copied().unwrap_or(0);
            plan.extend(all_pages(i, page_count(doc), rotate));
            if o.bookmarks {
                bookmarks.push(SourceBookmark {
                    src: i,
                    title: stem(&inputs[i].path),
                    keep_children: true,
                });
            }
            ctx.progress.report(i as u64 + 1, docs.len() as u64 + 1);
        }
        let mut out = assemble(
            &docs,
            &plan,
            &AssembleOptions {
                bookmarks,
                keep_outlines: false,
            },
        )?;
        ctx.cancel.check()?;
        let produced = produce(&mut out, ctx, file_name(&inputs[0].path), warnings)?;
        ctx.progress.report(1, 1);
        Ok(vec![produced])
    }
}
