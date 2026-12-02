//! Texte positionné des pages (PDFium) : chaque caractère avec son
//! rectangle dans le repère de la page **affichée** (origine en haut à
//! gauche, rotation et CropBox comprises), sa taille et sa police.
//! Sert à la censure, à la comparaison et aux conversions depuis PDF.

use pdfium_render::prelude::*;

use crate::error::{Error, Result};
use crate::geometry::{page_geometry, PageGeometry};
use crate::raster;
use crate::tool::InputFile;

#[derive(Debug, Clone)]
pub struct Glyph {
    pub text: String,
    /// Gauche, haut, droite, bas, en points affichés.
    pub rect: [f64; 4],
    pub font_size: f64,
    pub font: String,
    pub bold: bool,
    pub italic: bool,
}

#[derive(Debug, Clone)]
pub struct PageText {
    /// Numéro de page, à partir de 1.
    pub number: u32,
    /// Taille de la page affichée, en points.
    pub width: f64,
    pub height: f64,
    pub glyphs: Vec<Glyph>,
}

pub(crate) fn to_display(g: &PageGeometry, r: &PdfRect) -> Option<[f64; 4]> {
    let inv = g.display_to_user.invert()?;
    let pts = [
        (f64::from(r.left().value), f64::from(r.bottom().value)),
        (f64::from(r.right().value), f64::from(r.bottom().value)),
        (f64::from(r.left().value), f64::from(r.top().value)),
        (f64::from(r.right().value), f64::from(r.top().value)),
    ]
    .map(|(x, y)| inv.apply(x, y));
    let xs = pts.map(|p| p.0);
    let ys = pts.map(|p| p.1);
    Some([
        xs.iter().copied().fold(f64::MAX, f64::min),
        ys.iter().copied().fold(f64::MAX, f64::min),
        xs.iter().copied().fold(f64::MIN, f64::max),
        ys.iter().copied().fold(f64::MIN, f64::max),
    ])
}

/// Caractères d'une page PDFium.
pub(crate) fn page_glyphs(page: &PdfPage<'_>, g: &PageGeometry) -> Vec<Glyph> {
    let Ok(text) = page.text() else { return vec![] };
    text.chars()
        .iter()
        .filter_map(|c| {
            let s = c.unicode_string()?;
            let rect = to_display(g, &c.loose_bounds().ok()?)?;
            let font = c.font_name();
            let lower = font.to_ascii_lowercase();
            let bold = matches!(
                c.font_weight(),
                Some(
                    PdfFontWeight::Weight600
                        | PdfFontWeight::Weight700Bold
                        | PdfFontWeight::Weight800
                        | PdfFontWeight::Weight900
                )
            ) || lower.contains("bold")
                || lower.contains("black")
                || lower.contains("heavy");
            let italic =
                c.font_is_italic() || lower.contains("italic") || lower.contains("oblique");
            Some(Glyph {
                text: s,
                rect,
                font_size: f64::from(c.scaled_font_size().value),
                font,
                bold,
                italic,
            })
        })
        .collect()
}

/// Rectangles englobants d'une suite de caractères, un par ligne.
pub fn line_rects(chars: &[&Glyph]) -> Vec<[f64; 4]> {
    let mut out: Vec<[f64; 4]> = Vec::new();
    for c in chars {
        if c.text.trim().is_empty() {
            continue;
        }
        match out.last_mut() {
            Some(r)
                if (c.rect[1] - r[1]).abs() < (r[3] - r[1]) * 0.5 && c.rect[0] >= r[0] - 2.0 =>
            {
                r[0] = r[0].min(c.rect[0]);
                r[1] = r[1].min(c.rect[1]);
                r[2] = r[2].max(c.rect[2]);
                r[3] = r[3].max(c.rect[3]);
            }
            _ => out.push(c.rect),
        }
    }
    out
}

pub(crate) fn load<'a>(pdfium: &'a Pdfium, input: &InputFile) -> Result<PdfDocument<'a>> {
    let pw = input.password.as_ref().map(|p| p.expose());
    pdfium
        .load_pdf_from_file(&input.path, pw)
        .map_err(|e| Error::MalformedPdf {
            path: input.path.clone(),
            detail: e.to_string(),
        })
}

/// Texte positionné de toutes les pages.
pub fn extract(input: &InputFile) -> Result<Vec<PageText>> {
    let geometry = crate::document::open(input)?;
    let pages = geometry.doc.get_pages();
    let pdfium = raster::init(None)?;
    let doc = load(pdfium, input)?;
    let mut out = Vec::new();
    for (i, page) in doc.pages().iter().enumerate() {
        let number = u32::try_from(i + 1).unwrap_or(u32::MAX);
        let Some(&pid) = pages.get(&number) else {
            continue;
        };
        let g = page_geometry(&geometry.doc, pid);
        out.push(PageText {
            number,
            width: g.width,
            height: g.height,
            glyphs: page_glyphs(&page, &g),
        });
    }
    Ok(out)
}
