//! Conversions depuis PDF : Markdown, Word, PowerPoint, Excel. Toutes
//! partent de l'analyse de mise en page maison (`crate::layout`), après
//! un OCR des pages sans texte quand Tesseract est disponible.
//!
//! La structure (titres, paragraphes, listes, tableaux, images) est
//! reconstruite ; la mise en page exacte ne l'est pas.

mod docx;
mod pptx;
mod xlsx;

use std::io::Write as _;

use serde::{Deserialize, Serialize};

use super::common::stem;
use super::ocr::{Ocr, OcrOptions};
use crate::error::{Error, Result};
use crate::layout::{analyze, PageLayout};
use crate::raster;
use crate::tool::{Category, InputFile, InputMode, Produced, RunContext, Tool, ToolMeta};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct FromPdfOptions {
    /// Reconnaître le texte des pages numérisées (Tesseract).
    pub ocr: bool,
    /// Langues de l'OCR.
    pub languages: Vec<String>,
}

impl Default for FromPdfOptions {
    fn default() -> Self {
        FromPdfOptions {
            ocr: true,
            languages: vec!["fra".into(), "eng".into()],
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Target {
    Markdown,
    Word,
    PowerPoint,
    Excel,
}

pub struct FromPdf(pub Target);

pub const MARKDOWN: FromPdf = FromPdf(Target::Markdown);
pub const WORD: FromPdf = FromPdf(Target::Word);
pub const POWERPOINT: FromPdf = FromPdf(Target::PowerPoint);
pub const EXCEL: FromPdf = FromPdf(Target::Excel);

/// Pages sans texte : OCR si possible. Renvoie le fichier à analyser.
fn prepare(
    input: &InputFile,
    o: &FromPdfOptions,
    ctx: &RunContext<'_>,
    warnings: &mut Vec<String>,
) -> Result<InputFile> {
    let texts = raster::page_texts(input)?;
    let empty = texts
        .iter()
        .any(|t| t.chars().filter(|c| !c.is_whitespace()).count() < 3);
    if !empty {
        return Ok(input.clone());
    }
    if !o.ocr {
        warnings.push("scanned_pages_without_ocr".to_owned());
        return Ok(input.clone());
    }
    let opts = OcrOptions {
        languages: o.languages.clone(),
        skip_text_pages: true,
        export_text: false,
        ..Default::default()
    };
    match Ocr
        .validate(&opts)
        .and_then(|()| Ocr.run(std::slice::from_ref(input), &opts, ctx))
    {
        Ok(mut out) if !out.is_empty() => {
            warnings.push("ocr_applied".to_owned());
            let p = out.remove(0);
            Ok(InputFile {
                path: p.path,
                password: None,
            })
        }
        Ok(_) => Ok(input.clone()),
        Err(Error::Cancelled) => Err(Error::Cancelled),
        Err(_) => {
            warnings.push("scanned_pages_without_ocr".to_owned());
            Ok(input.clone())
        }
    }
}

fn write(
    ctx: &RunContext<'_>,
    bytes: &[u8],
    ext: &str,
    file_name: String,
    warnings: Vec<String>,
) -> Result<Produced> {
    let path = ctx.scratch.join(format!("{}.{ext}", uuid::Uuid::new_v4()));
    std::fs::write(&path, bytes).map_err(|e| Error::io(&path, e))?;
    Ok(Produced {
        path,
        file_name,
        warnings,
        report: None,
    })
}

pub(crate) fn png(img: &image::DynamicImage) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    img.write_to(&mut std::io::Cursor::new(&mut out), image::ImageFormat::Png)
        .ok()?;
    Some(out)
}

/// Échappement XML (texte et attributs), caractères interdits retirés.
pub(crate) fn xml(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\t' | '\n' | '\r' => out.push(c),
            c if (c as u32) < 0x20 || matches!(c as u32, 0xFFFE | 0xFFFF) => {}
            c => out.push(c),
        }
    }
    out
}

/// Archive ZIP en mémoire (formats OOXML, Markdown avec images).
pub(crate) fn zip(entries: &[(String, Vec<u8>)]) -> Result<Vec<u8>> {
    let mut buf = std::io::Cursor::new(Vec::new());
    {
        let mut z = zip::ZipWriter::new(&mut buf);
        let opts = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated);
        for (name, data) in entries {
            z.start_file(name.as_str(), opts)
                .map_err(|e| Error::Internal(e.to_string()))?;
            z.write_all(data)
                .map_err(|e| Error::Internal(e.to_string()))?;
        }
        z.finish().map_err(|e| Error::Internal(e.to_string()))?;
    }
    Ok(buf.into_inner())
}

fn markdown(
    pages: &[PageLayout],
    base: &str,
    ctx: &RunContext<'_>,
    warnings: Vec<String>,
) -> Result<Produced> {
    let name = |p: u32, i: usize| format!("images/page{p}-{}.png", i + 1);
    let text = crate::markdown::render(pages, &name);
    let images: Vec<(String, Vec<u8>)> = pages
        .iter()
        .flat_map(|p| {
            p.images.iter().enumerate().filter_map(move |(i, img)| {
                (img.width() > 1)
                    .then(|| png(img))
                    .flatten()
                    .map(|b| (name(p.number, i), b))
            })
        })
        .collect();
    if images.is_empty() {
        return write(ctx, text.as_bytes(), "md", format!("{base}.md"), warnings);
    }
    let mut entries = vec![(format!("{base}.md"), text.into_bytes())];
    entries.extend(images);
    write(ctx, &zip(&entries)?, "zip", format!("{base}.zip"), warnings)
}

impl Tool for FromPdf {
    type Options = FromPdfOptions;

    fn meta(&self) -> ToolMeta {
        let id = match self.0 {
            Target::Markdown => "pdf_to_markdown",
            Target::Word => "pdf_to_word",
            Target::PowerPoint => "pdf_to_powerpoint",
            Target::Excel => "pdf_to_excel",
        };
        ToolMeta {
            id,
            category: Category::Convert,
            input_mode: InputMode::PerFile,
            accepts: &["pdf"],
            default_suffix: "",
            path_options: &[],
        }
    }

    fn validate(&self, o: &FromPdfOptions) -> Result<()> {
        if o.ocr {
            Ocr.validate(&OcrOptions {
                languages: o.languages.clone(),
                ..Default::default()
            })?;
        }
        Ok(())
    }

    fn run(
        &self,
        inputs: &[InputFile],
        o: &FromPdfOptions,
        ctx: &RunContext<'_>,
    ) -> Result<Vec<Produced>> {
        let mut out = Vec::new();
        for input in inputs {
            ctx.cancel.check()?;
            let mut warnings = Vec::new();
            let source = prepare(input, o, ctx, &mut warnings)?;
            ctx.cancel.check()?;
            let with_images = self.0 != Target::Excel;
            let pages = analyze(&source, with_images)?;
            let base = stem(&input.path);
            let produced = match self.0 {
                Target::Markdown => markdown(&pages, &base, ctx, warnings)?,
                Target::Word => write(
                    ctx,
                    &docx::build(&pages)?,
                    "docx",
                    format!("{base}.docx"),
                    warnings,
                )?,
                Target::PowerPoint => {
                    let backgrounds = pptx::backgrounds(&source, &pages)?;
                    write(
                        ctx,
                        &pptx::build(&pages, &backgrounds)?,
                        "pptx",
                        format!("{base}.pptx"),
                        warnings,
                    )?
                }
                Target::Excel => {
                    let (bytes, tables) = xlsx::build(&pages)?;
                    if tables == 0 {
                        warnings.push("no_tables_found".to_owned());
                    }
                    write(ctx, &bytes, "xlsx", format!("{base}.xlsx"), warnings)?
                }
            };
            out.push(produced);
        }
        Ok(out)
    }
}
