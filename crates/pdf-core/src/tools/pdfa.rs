//! PDF → PDF/A (1b, 2b, 3b). Voir `crate::pdfa` pour ce qui est corrigé
//! et ce qui fait échouer la conversion.

use std::time::SystemTime;

use serde::{Deserialize, Serialize};

use super::common::{file_name, open_all, produce};
use crate::error::{Error, Result};
use crate::pdfa::{convert, Level};
use crate::tool::{Category, InputFile, InputMode, Produced, RunContext, Tool, ToolMeta};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct PdfaOptions {
    pub level: Level,
}

impl Default for PdfaOptions {
    fn default() -> Self {
        PdfaOptions { level: Level::A2b }
    }
}

pub struct Pdfa;

impl Tool for Pdfa {
    type Options = PdfaOptions;

    fn meta(&self) -> ToolMeta {
        ToolMeta {
            id: "pdf_to_pdfa",
            category: Category::Convert,
            input_mode: InputMode::PerFile,
            accepts: super::images_to_pdf::PDF_OR_IMAGES,
            default_suffix: "_pdfa",
            path_options: &[],
        }
    }

    fn validate(&self, _: &PdfaOptions) -> Result<()> {
        Ok(())
    }

    fn run(
        &self,
        inputs: &[InputFile],
        o: &PdfaOptions,
        ctx: &RunContext<'_>,
    ) -> Result<Vec<Produced>> {
        let mut out = Vec::new();
        for input in inputs {
            ctx.cancel.check()?;
            let (mut docs, mut warnings) = open_all(std::slice::from_ref(input))?;
            let doc = &mut docs[0];
            if crate::document::has_digital_signature(doc) {
                warnings.push("digital_signature_invalidated".to_owned());
            }
            let report = convert(doc, o.level, SystemTime::now());
            if !report.issues.is_empty() {
                return Err(Error::NotConformant(report.issues.join(" ; ")));
            }
            if !report.removed.is_empty() {
                warnings.push("pdfa_removed_content".to_owned());
            }
            let mut p = produce(doc, ctx, file_name(&input.path), warnings)?;
            p.report = serde_json::to_value(&report).ok();
            out.push(p);
        }
        Ok(out)
    }
}
