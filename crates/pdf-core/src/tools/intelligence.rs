//! Intelligence locale (Ollama) : résumer et traduire un PDF. Désactivé
//! par défaut dans l'app ; uniquement un modèle sur cet ordinateur.
//!
//! - Résumer : texte reconstruit (`layout`), découpé en morceaux pour les
//!   longs documents (résumé de chaque morceau, puis synthèse).
//! - Traduire : chaque bloc de texte (titres, paragraphes, listes) est
//!   traduit puis réécrit à sa place (PDFium) ; le texte d'origine est
//!   retiré quand il est accessible, sinon recouvert (avertissement).
//!   Les tableaux et le texte des images ne sont pas traduits.

use pdfium_render::prelude::*;
use serde::{Deserialize, Serialize};

use super::common::stem;
use crate::error::{Error, Result};
use crate::geometry::{page_geometry, Matrix};
use crate::layout::{analyze, Block, PageLayout};
use crate::llm;
use crate::raster;
use crate::textlayer::{load, to_display};
use crate::tool::{Category, InputFile, InputMode, Produced, RunContext, Tool, ToolMeta};

static SANS: &[u8] = include_bytes!("../../assets/fonts/LiberationSans-Regular.ttf");
static SANS_BOLD: &[u8] = include_bytes!("../../assets/fonts/LiberationSans-Bold.ttf");

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SummaryLength {
    Short,
    Detailed,
    KeyPoints,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct SummarizeOptions {
    pub model: String,
    pub length: SummaryLength,
    /// Langue du résumé (« français », « English »…) ; vide : celle du document.
    pub language: String,
    pub port: u16,
}

impl Default for SummarizeOptions {
    fn default() -> Self {
        SummarizeOptions {
            model: String::new(),
            length: SummaryLength::Short,
            language: String::new(),
            port: llm::DEFAULT_PORT,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct TranslateOptions {
    pub model: String,
    /// Langue cible, en clair (« English », « español »…).
    pub target: String,
    pub port: u16,
}

impl Default for TranslateOptions {
    fn default() -> Self {
        TranslateOptions {
            model: String::new(),
            target: "English".into(),
            port: llm::DEFAULT_PORT,
        }
    }
}

fn check_model(model: &str) -> Result<()> {
    let ok = !model.trim().is_empty()
        && model.len() <= 200
        && model
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "-_.:/".contains(c));
    if ok {
        Ok(())
    } else {
        Err(Error::InvalidOptions("modèle local à choisir".into()))
    }
}

fn check_language(l: &str) -> Result<()> {
    if l.chars().count() > 40 || l.chars().any(|c| c.is_control() || "{}<>\"".contains(c)) {
        return Err(Error::InvalidOptions("langue invalide".into()));
    }
    Ok(())
}

fn block_text(b: &Block) -> Option<String> {
    match b {
        Block::Heading { text, .. } => Some(text.clone()),
        Block::Paragraph { spans } | Block::ListItem { spans, .. } => {
            Some(spans.iter().map(|s| s.text.as_str()).collect::<String>())
        }
        _ => None,
    }
}

/// Morceaux de texte d'environ `max` caractères, coupés entre paragraphes.
fn chunks(pages: &[PageLayout], max: usize) -> Vec<String> {
    let mut out = vec![String::new()];
    for p in pages {
        for b in &p.blocks {
            let Some(t) = block_text(b) else { continue };
            let cur = out.last().map_or(0, String::len);
            if cur > 0 && cur + t.len() > max {
                out.push(String::new());
            }
            if let Some(c) = out.last_mut() {
                c.push_str(&t);
                c.push_str("\n\n");
            }
        }
    }
    out.retain(|c| !c.trim().is_empty());
    out
}

pub struct Summarize;
pub struct Translate;

impl Tool for Summarize {
    type Options = SummarizeOptions;

    fn meta(&self) -> ToolMeta {
        ToolMeta {
            id: "summarize",
            category: Category::Intelligence,
            input_mode: InputMode::PerFile,
            accepts: &["pdf"],
            default_suffix: "_resume",
            path_options: &[],
        }
    }

    fn validate(&self, o: &SummarizeOptions) -> Result<()> {
        check_model(&o.model)?;
        check_language(&o.language)
    }

    fn run(
        &self,
        inputs: &[InputFile],
        o: &SummarizeOptions,
        ctx: &RunContext<'_>,
    ) -> Result<Vec<Produced>> {
        let mut out = Vec::new();
        for input in inputs {
            let pages = analyze(input, false)?;
            let parts = chunks(&pages, 9000);
            if parts.is_empty() {
                return Err(Error::InvalidOptions(
                    "aucun texte à résumer (PDF numérisé : passez d'abord l'OCR)".into(),
                ));
            }
            let lang = if o.language.trim().is_empty() {
                "the same language as the document".to_owned()
            } else {
                o.language.trim().to_owned()
            };
            let shape = match o.length {
                SummaryLength::Short => "a short summary of 3 to 5 sentences",
                SummaryLength::Detailed => "a detailed summary with one paragraph per main section, using Markdown headings",
                SummaryLength::KeyPoints => "a list of the 5 to 10 key points, as a Markdown bullet list",
            };
            let system = format!("You summarize documents faithfully. Write in {lang}. Do not invent facts that are not in the text. Output only the summary, in Markdown.");
            let total = parts.len() as u64 + 1;
            let summary = if parts.len() == 1 {
                llm::generate(
                    o.port,
                    &o.model,
                    &system,
                    &format!("Write {shape} of this document:\n\n{}", parts[0]),
                    ctx.cancel,
                )?
            } else {
                let mut notes = Vec::new();
                for (i, part) in parts.iter().enumerate() {
                    ctx.progress.report(i as u64, total);
                    notes.push(llm::generate(o.port, &o.model, &system, &format!("Summarize the key information of this part ({} of {}) as a concise bullet list:\n\n{part}", i + 1, parts.len()), ctx.cancel)?);
                }
                llm::generate(o.port, &o.model, &system, &format!("Here are notes taken on each part of a document. Write {shape} of the whole document from them:\n\n{}", notes.join("\n\n")), ctx.cancel)?
            };
            ctx.progress.report(total, total);
            let name = stem(&input.path);
            let text = format!("# {name}\n\n{summary}\n\n---\n\n*Résumé produit par un modèle local ({}) : vérifiez les informations importantes dans le document.*\n", o.model);
            let path = ctx.scratch.join(format!("{}.md", uuid::Uuid::new_v4()));
            std::fs::write(&path, text).map_err(|e| Error::io(&path, e))?;
            out.push(Produced {
                path,
                file_name: format!("{name}.md"),
                warnings: vec!["ai_generated".into()],
                report: None,
            });
        }
        Ok(out)
    }
}

/// Traduit une page : segments numérotés envoyés ensemble, repli bloc par
/// bloc si la réponse ne garde pas la numérotation.
fn translate_segments(
    o: &TranslateOptions,
    segments: &[String],
    cancel: &crate::progress::CancelToken,
) -> Result<Vec<String>> {
    if segments.is_empty() {
        return Ok(vec![]);
    }
    let system = format!("You are a professional translator. Translate into {}. Keep numbers, names, URLs and punctuation. Output only the translation.", o.target.trim());
    let mut prompt = String::from("Translate each segment. Keep the markers <<1>>, <<2>>… exactly, one per segment, in the same order, and nothing else.\n\n");
    for (i, s) in segments.iter().enumerate() {
        prompt.push_str(&format!("<<{}>> {}\n", i + 1, s));
    }
    let answer = llm::generate(o.port, &o.model, &system, &prompt, cancel)?;
    let mut parsed = vec![None; segments.len()];
    for part in answer.split("<<").skip(1) {
        if let Some((n, text)) = part.split_once(">>") {
            if let Some(slot) = n
                .trim()
                .parse::<usize>()
                .ok()
                .and_then(|n| parsed.get_mut(n.wrapping_sub(1)))
            {
                *slot = Some(text.trim().to_owned());
            }
        }
    }
    segments
        .iter()
        .zip(parsed)
        .map(|(src, got)| match got {
            Some(t) if !t.is_empty() => Ok(t),
            _ => llm::generate(o.port, &o.model, &system, src, cancel),
        })
        .collect()
}

/// Largeur d'un texte dans la police Liberation (points).
fn width(face: &ttf_parser::Face<'_>, text: &str, size: f64) -> f64 {
    let upem = f64::from(face.units_per_em());
    text.chars()
        .map(|c| {
            face.glyph_index(c)
                .and_then(|g| face.glyph_hor_advance(g))
                .map_or(upem * 0.5, f64::from)
        })
        .sum::<f64>()
        * size
        / upem
}

fn wrap(face: &ttf_parser::Face<'_>, text: &str, size: f64, max: f64) -> Vec<String> {
    let mut lines = Vec::new();
    let mut line = String::new();
    for word in text.split_whitespace() {
        let candidate = if line.is_empty() {
            word.to_owned()
        } else {
            format!("{line} {word}")
        };
        if !line.is_empty() && width(face, &candidate, size) > max {
            lines.push(std::mem::replace(&mut line, word.to_owned()));
        } else {
            line = candidate;
        }
    }
    if !line.is_empty() {
        lines.push(line);
    }
    lines
}

impl Tool for Translate {
    type Options = TranslateOptions;

    fn meta(&self) -> ToolMeta {
        ToolMeta {
            id: "translate",
            category: Category::Intelligence,
            input_mode: InputMode::PerFile,
            accepts: &["pdf"],
            default_suffix: "_traduit",
            path_options: &[],
        }
    }

    fn validate(&self, o: &TranslateOptions) -> Result<()> {
        check_model(&o.model)?;
        check_language(&o.target)?;
        if o.target.trim().is_empty() {
            return Err(Error::InvalidOptions("langue cible à choisir".into()));
        }
        Ok(())
    }

    fn run(
        &self,
        inputs: &[InputFile],
        o: &TranslateOptions,
        ctx: &RunContext<'_>,
    ) -> Result<Vec<Produced>> {
        let mut out = Vec::new();
        for input in inputs {
            let layouts = analyze(input, false)?;
            let mut edits = Vec::new();
            let total = layouts.len() as u64;
            for (pi, layout) in layouts.iter().enumerate() {
                ctx.cancel.check()?;
                let targets: Vec<(usize, String)> = layout
                    .blocks
                    .iter()
                    .enumerate()
                    .filter_map(|(k, b)| {
                        block_text(b)
                            .filter(|t| t.chars().any(char::is_alphabetic))
                            .map(|t| (k, t))
                    })
                    .collect();
                if targets.is_empty() {
                    continue;
                }
                let translated = translate_segments(
                    o,
                    &targets.iter().map(|(_, t)| t.clone()).collect::<Vec<_>>(),
                    ctx.cancel,
                )?;
                for ((k, _), text) in targets.iter().zip(translated) {
                    let Some(frame) = layout.frames.get(*k) else {
                        continue;
                    };
                    edits.push(BlockEdit {
                        page: layout.number,
                        rect: frame.rect,
                        size: frame.size,
                        heading: matches!(layout.blocks.get(*k), Some(Block::Heading { .. })),
                        text,
                    });
                }
                ctx.progress.report(pi as u64 + 1, total);
            }
            let path = ctx.scratch.join(format!("{}.pdf", uuid::Uuid::new_v4()));
            let overlaid = write_edits(input, &edits, &path)?;
            let mut warnings = vec!["ai_generated".to_owned()];
            if overlaid {
                warnings.push("translation_overlaid".into());
            }
            out.push(Produced {
                path,
                file_name: format!("{}.pdf", stem(&input.path)),
                warnings,
                report: None,
            });
        }
        Ok(out)
    }
}

/// Remplacement du texte d'un bloc (rectangle en points affichés).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BlockEdit {
    pub page: u32,
    pub rect: [f64; 4],
    /// Taille du texte d'origine (0 : 11 pt).
    #[serde(default)]
    pub size: f64,
    #[serde(default)]
    pub heading: bool,
    pub text: String,
}

/// Réécrit des blocs : objets texte d'origine retirés (premier niveau),
/// nouveau texte en Liberation Sans, taille réduite (jusqu'à 40 %) pour
/// tenir dans le bloc. Renvoie `true` si un texte d'origine imbriqué a dû
/// être recouvert d'un fond blanc.
pub fn write_edits(input: &InputFile, edits: &[BlockEdit], dest: &std::path::Path) -> Result<bool> {
    let regular = ttf_parser::Face::parse(SANS, 0).map_err(|e| Error::Internal(e.to_string()))?;
    let geometry = crate::document::open(input)?;
    let lopdf_pages = geometry.doc.get_pages();
    let pdfium = raster::init(None)?;
    let mut doc = load(pdfium, input)?;
    let font = doc
        .fonts_mut()
        .load_true_type_from_bytes(SANS, true)
        .map_err(|e| Error::Internal(e.to_string()))?;
    let bold = doc
        .fonts_mut()
        .load_true_type_from_bytes(SANS_BOLD, true)
        .map_err(|e| Error::Internal(e.to_string()))?;
    let mut overlaid = false;
    let mut pages: Vec<u32> = edits.iter().map(|e| e.page).collect();
    pages.sort_unstable();
    pages.dedup();
    for number in pages {
        let Some(&pid) = lopdf_pages.get(&number) else {
            return Err(Error::PageOutOfRange {
                page: number,
                count: u32::try_from(lopdf_pages.len()).unwrap_or(u32::MAX),
            });
        };
        let g = page_geometry(&geometry.doc, pid);
        let index = PdfPageIndex::try_from(number.saturating_sub(1))
            .map_err(|_| Error::Internal("page".into()))?;
        let mut page = doc
            .pages()
            .get(index)
            .map_err(|e| Error::Internal(e.to_string()))?;
        let mine: Vec<&BlockEdit> = edits.iter().filter(|e| e.page == number).collect();
        let mut hit = vec![false; mine.len()];
        let mut remove = Vec::new();
        for (i, obj) in page.objects().iter().enumerate() {
            if obj.object_type() != PdfPageObjectType::Text {
                continue;
            }
            let Some(b) = obj.bounds().ok().and_then(|q| to_display(&g, &q.to_rect())) else {
                continue;
            };
            let (cx, cy) = ((b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0);
            if let Some(f) = mine.iter().position(|e| {
                cx >= e.rect[0] - 1.0
                    && cx <= e.rect[2] + 1.0
                    && cy >= e.rect[1] - 1.0
                    && cy <= e.rect[3] + 1.0
            }) {
                hit[f] = true;
                remove.push(i);
            }
        }
        for i in remove.into_iter().rev() {
            let _ = page.objects_mut().remove_object_at_index(i);
        }
        for (edit, removed) in mine.iter().zip(&hit) {
            let rect = edit.rect;
            let start = if edit.size > 0.0 { edit.size } else { 11.0 };
            let (w, h) = (
                (rect[2] - rect[0]).max(20.0),
                (rect[3] - rect[1]).max(start),
            );
            let mut size = start;
            let mut lines = wrap(&regular, &edit.text, size, w);
            while (lines.len() as f64) * size * 1.2 > h * 1.15 && size > start * 0.6 {
                size *= 0.93;
                lines = wrap(&regular, &edit.text, size, w);
            }
            if !removed {
                overlaid = true;
                let corners = [(rect[0], rect[1]), (rect[2], rect[3])]
                    .map(|(x, y)| g.display_to_user.apply(x, y));
                let r = PdfRect::new_from_values(
                    corners[0].1.min(corners[1].1) as f32,
                    corners[0].0.min(corners[1].0) as f32,
                    corners[0].1.max(corners[1].1) as f32,
                    corners[0].0.max(corners[1].0) as f32,
                );
                let _ = page.objects_mut().create_path_object_rect(
                    r,
                    None,
                    None,
                    Some(PdfColor::WHITE),
                );
            }
            for (li, line) in lines.iter().enumerate() {
                let baseline = rect[1] + size * 0.85 + li as f64 * size * 1.2;
                let m = Matrix([1.0, 0.0, 0.0, -1.0, rect[0], baseline]).then(g.display_to_user);
                let Ok(mut obj) = page.objects_mut().create_text_object(
                    PdfPoints::ZERO,
                    PdfPoints::ZERO,
                    line,
                    if edit.heading { bold } else { font },
                    PdfPoints::new(size as f32),
                ) else {
                    continue;
                };
                let [a, b, c, d, e, f] = m.0.map(|v| v as f32);
                let _ = obj.transform(a, b, c, d, e, f);
            }
        }
        page.regenerate_content()
            .map_err(|e| Error::Internal(e.to_string()))?;
    }
    doc.save_to_file(dest)
        .map_err(|e| Error::Internal(e.to_string()))?;
    Ok(overlaid)
}

/// Remplacer du texte : applique des propositions validées par
/// l'utilisateur (assistant IA) à leurs blocs. Entièrement local.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct RewriteOptions {
    pub edits: Vec<BlockEdit>,
}

pub struct Rewrite;

impl Tool for Rewrite {
    type Options = RewriteOptions;

    fn meta(&self) -> ToolMeta {
        ToolMeta {
            id: "rewrite",
            category: Category::Edit,
            input_mode: InputMode::PerFile,
            accepts: &["pdf"],
            default_suffix: "_revu",
            path_options: &[],
        }
    }

    fn validate(&self, o: &RewriteOptions) -> Result<()> {
        if o.edits.is_empty() || o.edits.len() > 5_000 {
            return Err(Error::InvalidOptions("aucun bloc à remplacer".into()));
        }
        if o.edits.iter().any(|e| {
            e.page == 0
                || e.text.chars().count() > 20_000
                || e.rect.iter().any(|v| !v.is_finite())
                || e.rect[2] <= e.rect[0]
                || e.rect[3] <= e.rect[1]
        }) {
            return Err(Error::InvalidOptions("bloc invalide".into()));
        }
        Ok(())
    }

    fn run(
        &self,
        inputs: &[InputFile],
        o: &RewriteOptions,
        ctx: &RunContext<'_>,
    ) -> Result<Vec<Produced>> {
        let mut out = Vec::new();
        for input in inputs {
            ctx.cancel.check()?;
            let path = ctx.scratch.join(format!("{}.pdf", uuid::Uuid::new_v4()));
            let overlaid = write_edits(input, &o.edits, &path)?;
            let warnings = if overlaid {
                vec!["translation_overlaid".to_owned()]
            } else {
                vec![]
            };
            out.push(Produced {
                path,
                file_name: format!("{}.pdf", stem(&input.path)),
                warnings,
                report: None,
            });
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn options_are_checked() {
        assert!(
            Summarize.validate(&SummarizeOptions::default()).is_err(),
            "modèle requis"
        );
        assert!(Summarize
            .validate(&SummarizeOptions {
                model: "llama3.2:3b".into(),
                ..Default::default()
            })
            .is_ok());
        assert!(Summarize
            .validate(&SummarizeOptions {
                model: "x; rm -rf".into(),
                ..Default::default()
            })
            .is_err());
        assert!(Translate
            .validate(&TranslateOptions {
                model: "m".into(),
                target: "{inject}".into(),
                ..Default::default()
            })
            .is_err());
    }

    #[test]
    fn wrapping_fits_width() {
        let face = ttf_parser::Face::parse(SANS, 0).unwrap_or_else(|e| panic!("{e}"));
        let lines = wrap(
            &face,
            "Le texte traduit doit tenir dans la largeur du bloc d'origine.",
            12.0,
            120.0,
        );
        assert!(
            lines.len() > 2
                && lines
                    .iter()
                    .all(|l| width(&face, l, 12.0) <= 120.0 || !l.contains(' '))
        );
    }
}
