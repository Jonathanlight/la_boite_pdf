//! Numéros de pages : 9 positions, marges, première page numérotée, numéro
//! de départ, plage, format libre (`{n}`, `{total}`), police standard,
//! taille, couleur, mode pages en vis-à-vis.

use lopdf::{dictionary, Object};
use serde::{Deserialize, Serialize};

use super::common::{file_name, open_all, produce};
use crate::content::{add_resources, append_over, free_name};
use crate::error::{Error, Result};
use crate::geometry::page_geometry;
use crate::metrics;
use crate::pages::PageSelection;
use crate::svg::fmt_num;
use crate::tool::{Category, InputFile, InputMode, Produced, RunContext, Tool, ToolMeta};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Anchor {
    TopLeft,
    TopCenter,
    TopRight,
    MiddleLeft,
    MiddleCenter,
    MiddleRight,
    BottomLeft,
    #[default]
    BottomCenter,
    BottomRight,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StdFont {
    #[default]
    Helvetica,
    HelveticaBold,
    Times,
    TimesBold,
    Courier,
}

impl StdFont {
    fn base_name(self) -> &'static str {
        match self {
            StdFont::Helvetica => "Helvetica",
            StdFont::HelveticaBold => "Helvetica-Bold",
            StdFont::Times => "Times-Roman",
            StdFont::TimesBold => "Times-Bold",
            StdFont::Courier => "Courier",
        }
    }

    /// Largeur d'un texte WinAnsi, en points.
    pub fn width(self, bytes: &[u8], size: f64) -> f64 {
        let table: Option<&[u16; 256]> = match self {
            StdFont::Helvetica => Some(&metrics::HELVETICA),
            StdFont::HelveticaBold => Some(&metrics::HELVETICA_BOLD),
            StdFont::Times => Some(&metrics::TIMES_ROMAN),
            StdFont::TimesBold => Some(&metrics::TIMES_BOLD),
            StdFont::Courier => None,
        };
        let units: u64 = bytes
            .iter()
            .map(|&b| table.map_or(600, |t| u64::from(t[usize::from(b)])))
            .sum();
        units as f64 * size / 1000.0
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct PageNumberOptions {
    pub position: Anchor,
    /// Marges horizontale et verticale, en points.
    pub margin_x: f64,
    pub margin_y: f64,
    /// Première page qui reçoit un numéro (à partir de 1).
    pub first_page: u32,
    /// Numéro affiché sur la première page numérotée.
    pub start_number: i64,
    pub pages: PageSelection,
    /// `{n}` = numéro, `{total}` = dernier numéro.
    pub format: String,
    pub font: StdFont,
    pub size: f64,
    pub color: String,
    /// Pages en vis-à-vis : gauche et droite inversées sur les pages paires.
    pub facing: bool,
}

impl Default for PageNumberOptions {
    fn default() -> Self {
        PageNumberOptions {
            position: Anchor::BottomCenter,
            margin_x: 36.0,
            margin_y: 28.0,
            first_page: 1,
            start_number: 1,
            pages: PageSelection::All,
            format: "{n}".into(),
            font: StdFont::Helvetica,
            size: 10.0,
            color: "#000000".into(),
            facing: false,
        }
    }
}

pub struct PageNumbers;

fn color(hex: &str) -> Result<[f64; 3]> {
    let h = hex.trim().trim_start_matches('#');
    let p = |i: usize| {
        h.get(i..i + 2)
            .and_then(|s| u8::from_str_radix(s, 16).ok())
            .map(|v| f64::from(v) / 255.0)
    };
    match (h.len(), p(0), p(2), p(4)) {
        (6, Some(r), Some(g), Some(b)) => Ok([r, g, b]),
        _ => Err(Error::InvalidOptions(format!("couleur invalide : {hex}"))),
    }
}

/// WinAnsi (voir `sign::win_ansi`) : caractères hors jeu remplacés par « ? ».
fn encode(text: &str) -> Vec<u8> {
    crate::tools::sign::win_ansi(text)
}

fn literal(bytes: &[u8]) -> Vec<u8> {
    let mut out = vec![b'('];
    for &b in bytes {
        if matches!(b, b'(' | b')' | b'\\') {
            out.push(b'\\');
        }
        out.push(b);
    }
    out.push(b')');
    out
}

impl Tool for PageNumbers {
    type Options = PageNumberOptions;

    fn meta(&self) -> ToolMeta {
        ToolMeta {
            id: "page_numbers",
            category: Category::Organize,
            input_mode: InputMode::PerFile,
            accepts: super::images_to_pdf::PDF_OR_IMAGES,
            default_suffix: "_numerote",
            path_options: &[],
        }
    }

    fn validate(&self, o: &PageNumberOptions) -> Result<()> {
        color(&o.color)?;
        if !(4.0..=96.0).contains(&o.size) {
            return Err(Error::InvalidOptions(
                "taille de police entre 4 et 96 pt".into(),
            ));
        }
        if !(0.0..=300.0).contains(&o.margin_x) || !(0.0..=300.0).contains(&o.margin_y) {
            return Err(Error::InvalidOptions("marges entre 0 et 300 pt".into()));
        }
        if o.first_page == 0 || o.format.chars().count() > 120 {
            return Err(Error::InvalidOptions(
                "format ou première page invalide".into(),
            ));
        }
        Ok(())
    }

    fn run(
        &self,
        inputs: &[InputFile],
        o: &PageNumberOptions,
        ctx: &RunContext<'_>,
    ) -> Result<Vec<Produced>> {
        let mut out = Vec::new();
        let [r, g, b] = color(&o.color)?;
        for input in inputs {
            let (mut docs, warnings) = open_all(std::slice::from_ref(input))?;
            let doc = &mut docs[0];
            let selected = o.pages.resolve(doc)?;
            let numbered: Vec<u32> = selected
                .into_iter()
                .filter(|p| *p >= o.first_page)
                .collect();
            let last = numbered.last().copied().unwrap_or(o.first_page);
            let total = o.start_number + i64::from(last) - i64::from(o.first_page);
            let font = doc.add_object(dictionary! {
                "Type" => "Font",
                "Subtype" => "Type1",
                "BaseFont" => o.font.base_name(),
                "Encoding" => "WinAnsiEncoding",
            });
            let pages = doc.get_pages();
            for (i, n) in numbered.iter().enumerate() {
                ctx.cancel.check()?;
                let Some(&page) = pages.get(n) else { continue };
                let number = o.start_number + i64::from(*n) - i64::from(o.first_page);
                let text = o
                    .format
                    .replace("{n}", &number.to_string())
                    .replace("{total}", &total.to_string());
                let bytes = encode(&text);
                let width = o.font.width(&bytes, o.size);
                let geo = page_geometry(doc, page);
                // Pages paires en vis-à-vis : gauche et droite échangées.
                let mut anchor = o.position;
                if o.facing && n % 2 == 0 {
                    anchor = match anchor {
                        Anchor::TopLeft => Anchor::TopRight,
                        Anchor::TopRight => Anchor::TopLeft,
                        Anchor::MiddleLeft => Anchor::MiddleRight,
                        Anchor::MiddleRight => Anchor::MiddleLeft,
                        Anchor::BottomLeft => Anchor::BottomRight,
                        Anchor::BottomRight => Anchor::BottomLeft,
                        other => other,
                    };
                }
                use Anchor::*;
                let x = match anchor {
                    TopLeft | MiddleLeft | BottomLeft => o.margin_x,
                    TopCenter | MiddleCenter | BottomCenter => (geo.width - width) / 2.0,
                    TopRight | MiddleRight | BottomRight => geo.width - o.margin_x - width,
                };
                // Ligne de base (axe y vers le bas), en tenant compte de la
                // hauteur des chiffres (≈ 0,72 em).
                let y = match anchor {
                    TopLeft | TopCenter | TopRight => o.margin_y + o.size * 0.72,
                    MiddleLeft | MiddleCenter | MiddleRight => (geo.height + o.size * 0.72) / 2.0,
                    BottomLeft | BottomCenter | BottomRight => geo.height - o.margin_y,
                };
                let name = free_name(doc, page, b"Font", "LbpNum");
                add_resources(
                    doc,
                    page,
                    b"Font",
                    &[(name.clone(), Object::Reference(font))],
                )?;
                let mut ops = String::from("q\n");
                for v in geo.display_to_user.0 {
                    fmt_num(&mut ops, v);
                    ops.push(' ');
                }
                ops.push_str("cm\n");
                for v in [r, g, b] {
                    fmt_num(&mut ops, v);
                    ops.push(' ');
                }
                ops.push_str(&format!("rg\nBT\n/{name} "));
                fmt_num(&mut ops, o.size);
                ops.push_str(" Tf\n1 0 0 -1 ");
                fmt_num(&mut ops, x);
                ops.push(' ');
                fmt_num(&mut ops, y);
                ops.push_str(" Tm\n");
                let mut body = ops.into_bytes();
                body.extend_from_slice(&literal(&bytes));
                body.extend_from_slice(b" Tj\nET\nQ\n");
                append_over(doc, page, &body)?;
                ctx.progress.report(i as u64 + 1, numbered.len() as u64);
            }
            out.push(produce(doc, ctx, file_name(&input.path), warnings)?);
        }
        Ok(out)
    }
}
