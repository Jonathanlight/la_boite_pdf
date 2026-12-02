//! Utilitaires partagés par les outils.

use std::path::Path;

use lopdf::Document;

use crate::document;
use crate::error::Result;
use crate::tool::{InputFile, Produced, RunContext};

pub fn stem(path: &Path) -> String {
    path.file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "document".into())
}

pub fn file_name(path: &Path) -> String {
    path.file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "document.pdf".into())
}

/// Enregistre `doc` dans le dossier de travail sous un nom temporaire.
pub fn produce(
    doc: &mut Document,
    ctx: &RunContext<'_>,
    file_name: String,
    warnings: Vec<String>,
) -> Result<Produced> {
    let dest = ctx.scratch.join(format!("{}.pdf", uuid::Uuid::new_v4()));
    doc.compress();
    document::save(doc, &dest)?;
    Ok(Produced {
        path: dest,
        file_name,
        warnings,
        report: None,
    })
}

/// Ouvre toutes les entrées ; signale les sorties qui perdront le
/// chiffrement d'origine.
pub fn open_all(inputs: &[InputFile]) -> Result<(Vec<Document>, Vec<String>)> {
    let mut docs = Vec::with_capacity(inputs.len());
    let mut warnings = Vec::new();
    for i in inputs {
        let pdf = document::open(i)?;
        if pdf.was_encrypted && !warnings.iter().any(|w| w == "output_not_encrypted") {
            warnings.push("output_not_encrypted".to_owned());
        }
        docs.push(pdf.doc);
    }
    Ok((docs, warnings))
}

/// Fichier de sortie temporaire dans le dossier de travail.
pub fn scratch_pdf(ctx: &RunContext<'_>) -> std::path::PathBuf {
    ctx.scratch.join(format!("{}.pdf", uuid::Uuid::new_v4()))
}

pub fn page_count(doc: &Document) -> u32 {
    u32::try_from(doc.get_pages().len()).unwrap_or(u32::MAX)
}
