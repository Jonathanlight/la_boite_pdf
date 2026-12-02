//! Word, PowerPoint, Excel → PDF via LibreOffice sans interface
//! (`soffice --headless --convert-to pdf`). Chaque conversion utilise un
//! profil LibreOffice isolé, jetable : aucune interférence avec une
//! installation de l'utilisateur, aucune donnée conservée.

use std::time::Duration;

use serde::{Deserialize, Serialize};

use super::common::stem;
use crate::error::{Error, Result};
use crate::sidecar::{command, wait, LIBREOFFICE};
use crate::tool::{Category, InputFile, InputMode, Produced, RunContext, Tool, ToolMeta};

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct OfficeOptions {}

pub struct OfficeToPdf {
    pub id: &'static str,
    pub accepts: &'static [&'static str],
}

pub const WORD: OfficeToPdf = OfficeToPdf {
    id: "word_to_pdf",
    accepts: &["doc", "docx", "odt", "rtf", "fodt"],
};
pub const POWERPOINT: OfficeToPdf = OfficeToPdf {
    id: "powerpoint_to_pdf",
    accepts: &["ppt", "pptx", "odp", "fodp"],
};
pub const EXCEL: OfficeToPdf = OfficeToPdf {
    id: "excel_to_pdf",
    accepts: &["xls", "xlsx", "ods", "csv", "fods"],
};

/// URL `file://` d'un dossier, pour l'option `-env:UserInstallation`.
fn file_url(p: &std::path::Path) -> String {
    let s = p.to_string_lossy().replace('\\', "/");
    if s.starts_with('/') {
        format!("file://{s}")
    } else {
        format!("file:///{s}")
    }
}

pub fn convert(input: &std::path::Path, ctx: &RunContext<'_>) -> Result<std::path::PathBuf> {
    let soffice = LIBREOFFICE.locate()?;
    let work = ctx.scratch.join(format!("lo-{}", uuid::Uuid::new_v4()));
    let profile = work.join("profile");
    let out_dir = work.join("out");
    std::fs::create_dir_all(&out_dir).map_err(|e| Error::io(&out_dir, e))?;
    let child = command(&soffice)
        .arg(format!("-env:UserInstallation={}", file_url(&profile)))
        .args([
            "--headless",
            "--norestore",
            "--nolockcheck",
            "--nodefault",
            "--convert-to",
            "pdf",
            "--outdir",
        ])
        .arg(&out_dir)
        .arg(input)
        .spawn()
        .map_err(|e| Error::io(&soffice, e))?;
    let out = wait(child, Duration::from_secs(240), ctx.cancel, &soffice)?;
    let pdf = out_dir.join(format!("{}.pdf", stem(input)));
    if !pdf.is_file() {
        let msg = String::from_utf8_lossy(&out.stderr).trim().to_owned();
        return Err(Error::MalformedPdf {
            path: input.to_path_buf(),
            detail: if msg.is_empty() {
                "LibreOffice n'a pas pu convertir ce fichier".into()
            } else {
                msg
            },
        });
    }
    Ok(pdf)
}

impl Tool for OfficeToPdf {
    type Options = OfficeOptions;

    fn meta(&self) -> ToolMeta {
        ToolMeta {
            id: self.id,
            category: Category::Convert,
            input_mode: InputMode::PerFile,
            accepts: self.accepts,
            default_suffix: "",
            path_options: &[],
        }
    }

    fn run(
        &self,
        inputs: &[InputFile],
        _: &OfficeOptions,
        ctx: &RunContext<'_>,
    ) -> Result<Vec<Produced>> {
        let mut out = Vec::new();
        for input in inputs {
            ctx.cancel.check()?;
            ctx.progress.report(0, 1);
            let pdf = convert(&input.path, ctx)?;
            ctx.progress.report(1, 1);
            out.push(Produced {
                path: pdf,
                file_name: format!("{}.pdf", stem(&input.path)),
                warnings: vec![],
                report: None,
            });
        }
        Ok(out)
    }
}
