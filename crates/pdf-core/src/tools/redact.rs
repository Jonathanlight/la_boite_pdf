//! Censurer : supprime réellement le texte et les pixels sous les zones.
//!
//! Méthode (pages concernées uniquement) :
//! 1. la page est rendue en image (PDFium), puis les zones sont peintes en
//!    noir dans les pixels eux-mêmes ;
//! 2. le contenu d'origine de la page (texte, images, tracés, annotations,
//!    champs) est retiré du fichier et remplacé par cette image ;
//! 3. les caractères **hors** zones sont réintroduits en texte invisible, à
//!    leur position : la page reste sélectionnable et indexable.
//!
//! Aucun rectangle n'est simplement posé par-dessus : le texte censuré n'est
//! plus dans le fichier. Les autres pages ne sont pas modifiées.

use std::collections::{BTreeMap, HashSet};

use lopdf::{dictionary, Document, Object, ObjectId, Stream};
use pdfium_render::prelude::*;
use regex::Regex;
use serde::{Deserialize, Serialize};

use super::common::{file_name, open_all, produce};
use super::compress::encode_jpeg;
use crate::error::{Error, Result};
use crate::geometry::{page_geometry, PageGeometry};
use crate::metrics;
use crate::raster;
use crate::svg::fmt_num;
use crate::tool::{Category, InputFile, InputMode, Produced, RunContext, Tool, ToolMeta};

/// Zone à censurer, en fractions de la page affichée.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Zone {
    pub page: u32,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Pattern {
    /// Texte exact (casse ignorée si `ignore_case`).
    Text {
        value: String,
        #[serde(default = "yes")]
        ignore_case: bool,
    },
    Regex {
        value: String,
    },
    Email,
    Phone,
    Iban,
}

fn yes() -> bool {
    true
}

impl Pattern {
    fn regex(&self) -> Result<Regex> {
        let src = match self {
            Pattern::Text { value, ignore_case } => {
                let esc = regex::escape(value.trim());
                if esc.is_empty() {
                    return Err(Error::InvalidOptions("texte à rechercher vide".into()));
                }
                if *ignore_case {
                    format!("(?i){esc}")
                } else {
                    esc
                }
            }
            Pattern::Regex { value } => value.clone(),
            Pattern::Email => r"[A-Za-z0-9._%+-]+@[A-Za-z0-9.-]+\.[A-Za-z]{2,}".into(),
            // Numéros français, puis internationaux (+xx …).
            // Limites de mot : pas de faux positif au milieu d'un IBAN.
            Pattern::Phone => {
                r"(?:\b(?:0[1-9](?:[\s.-]?\d{2}){4})\b)|(?:\+\d{1,3}(?:[\s.-]?\d{2,4}){2,5}\b)"
                    .into()
            }
            Pattern::Iban => {
                r"\b[A-Z]{2}\d{2}(?:\s?[A-Z0-9]{4}){2,7}(?:\s?[A-Z0-9]{1,4})?\b".into()
            }
        };
        regex::RegexBuilder::new(&src)
            .size_limit(1 << 20)
            .build()
            .map_err(|e| Error::InvalidOptions(format!("expression invalide : {e}")))
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct RedactOptions {
    pub zones: Vec<Zone>,
    /// Recherches appliquées en plus des zones (utile en lot ou en CLI).
    pub patterns: Vec<Pattern>,
    /// Retirer les métadonnées du document (auteur, titre, XMP…).
    pub clean_metadata: bool,
    /// Résolution des pages censurées.
    pub dpi: u32,
}

impl Default for RedactOptions {
    fn default() -> Self {
        RedactOptions {
            zones: vec![],
            patterns: vec![],
            clean_metadata: true,
            dpi: 200,
        }
    }
}

/// Résultat d'une recherche : le texte trouvé et ses zones.
#[derive(Debug, Clone, Serialize)]
pub struct Match {
    pub page: u32,
    pub text: String,
    pub zones: Vec<Zone>,
}

struct PageChar {
    text: String,
    /// Rectangle en points affichés (gauche, haut, droite, bas).
    rect: [f64; 4],
    font_size: f64,
}

fn to_display(g: &PageGeometry, r: &PdfRect) -> Option<[f64; 4]> {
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

/// Caractères d'une page, avec leur rectangle affiché.
fn page_chars(page: &PdfPage<'_>, g: &PageGeometry) -> Vec<PageChar> {
    let Ok(text) = page.text() else { return vec![] };
    text.chars()
        .iter()
        .filter_map(|c| {
            let s = c.unicode_string()?;
            let rect = to_display(g, &c.loose_bounds().ok()?)?;
            Some(PageChar {
                text: s,
                rect,
                font_size: f64::from(c.scaled_font_size().value),
            })
        })
        .collect()
}

/// Rectangles englobants d'une suite de caractères, un par ligne.
fn line_rects(chars: &[&PageChar]) -> Vec<[f64; 4]> {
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

fn load<'a>(pdfium: &'a Pdfium, input: &InputFile) -> Result<PdfDocument<'a>> {
    let pw = input.password.as_ref().map(|p| p.expose());
    pdfium
        .load_pdf_from_file(&input.path, pw)
        .map_err(|e| Error::MalformedPdf {
            path: input.path.clone(),
            detail: e.to_string(),
        })
}

/// Cherche les motifs dans tout le document.
pub fn find(input: &InputFile, patterns: &[Pattern]) -> Result<Vec<Match>> {
    let regexes: Vec<Regex> = patterns.iter().map(Pattern::regex).collect::<Result<_>>()?;
    let geometry = crate::document::open(input)?;
    let lopdf_pages = geometry.doc.get_pages();
    let pdfium = raster::init(None)?;
    let doc = load(pdfium, input)?;
    let mut out = Vec::new();
    for (i, page) in doc.pages().iter().enumerate() {
        let n = u32::try_from(i + 1).unwrap_or(u32::MAX);
        let Some(&pid) = lopdf_pages.get(&n) else {
            continue;
        };
        let g = page_geometry(&geometry.doc, pid);
        let chars = page_chars(&page, &g);
        // Texte de la page et position (en octets) de chaque caractère.
        let mut text = String::new();
        let mut starts = Vec::with_capacity(chars.len());
        for c in &chars {
            starts.push(text.len());
            text.push_str(&c.text);
        }
        for re in &regexes {
            for m in re.find_iter(&text) {
                let first = starts.partition_point(|s| *s < m.start());
                let last = starts.partition_point(|s| *s < m.end());
                let slice: Vec<&PageChar> = chars[first.min(chars.len())..last.min(chars.len())]
                    .iter()
                    .collect();
                let zones = line_rects(&slice)
                    .into_iter()
                    .map(|r| Zone {
                        page: n,
                        x: r[0] / g.width,
                        y: r[1] / g.height,
                        width: (r[2] - r[0]) / g.width,
                        height: (r[3] - r[1]) / g.height,
                    })
                    .collect::<Vec<_>>();
                if !zones.is_empty() {
                    out.push(Match {
                        page: n,
                        text: m.as_str().to_owned(),
                        zones,
                    });
                }
            }
        }
    }
    Ok(out)
}

fn intersects(r: &[f64; 4], z: &[f64; 4]) -> bool {
    r[0] < z[2] && z[0] < r[2] && r[1] < z[3] && z[1] < r[3]
}

/// Retire de l'AcroForm les champs dont un widget est sur une page censurée.
fn drop_fields_on(doc: &mut Document, pages: &HashSet<ObjectId>) {
    let Ok(root) = doc.trailer.get(b"Root").and_then(Object::as_reference) else {
        return;
    };
    let acro = doc
        .get_dictionary(root)
        .ok()
        .and_then(|c| c.get(b"AcroForm").ok().cloned());
    let (mut form, form_ref) = match acro {
        Some(Object::Reference(id)) => match doc.get_dictionary(id) {
            Ok(d) => (d.clone(), Some(id)),
            Err(_) => return,
        },
        Some(Object::Dictionary(d)) => (d, None),
        _ => return,
    };
    let Ok(fields) = form.get(b"Fields").and_then(Object::as_array).cloned() else {
        return;
    };
    let on_page = |doc: &Document, f: &Object| -> bool {
        let mut stack = vec![f.clone()];
        while let Some(o) = stack.pop() {
            let Ok(id) = o.as_reference() else { continue };
            let Ok(d) = doc.get_dictionary(id) else {
                continue;
            };
            if d.get(b"P")
                .and_then(Object::as_reference)
                .is_ok_and(|p| pages.contains(&p))
            {
                return true;
            }
            if let Ok(k) = d.get(b"Kids").and_then(Object::as_array) {
                stack.extend(k.iter().cloned());
            }
        }
        false
    };
    let kept: Vec<Object> = fields.into_iter().filter(|f| !on_page(doc, f)).collect();
    form.set("Fields", kept);
    match form_ref {
        Some(id) => {
            doc.objects.insert(id, Object::Dictionary(form));
        }
        None => {
            if let Ok(c) = doc.get_dictionary_mut(root) {
                c.set("AcroForm", form);
            }
        }
    }
}

/// Métadonnées, pièces jointes et scripts du document.
fn clean_metadata(doc: &mut Document) {
    doc.trailer.remove(b"Info");
    if let Ok(root) = doc.trailer.get(b"Root").and_then(Object::as_reference) {
        let names = doc
            .get_dictionary(root)
            .ok()
            .and_then(|c| c.get(b"Names").ok().cloned());
        if let Ok(c) = doc.get_dictionary_mut(root) {
            for k in [
                &b"Metadata"[..],
                b"PieceInfo",
                b"StructTreeRoot",
                b"MarkInfo",
                b"AF",
                b"OpenAction",
                b"AA",
            ] {
                c.remove(k);
            }
        }
        let names = match names {
            Some(Object::Reference(id)) => doc.get_dictionary_mut(id).ok(),
            Some(Object::Dictionary(_)) => doc
                .get_dictionary_mut(root)
                .ok()
                .and_then(|c| c.get_mut(b"Names").ok())
                .and_then(|o| o.as_dict_mut().ok()),
            _ => None,
        };
        if let Some(n) = names {
            n.remove(b"EmbeddedFiles");
            n.remove(b"JavaScript");
        }
    }
    let pages: Vec<ObjectId> = doc.get_pages().values().copied().collect();
    for p in pages {
        if let Ok(d) = doc.get_dictionary_mut(p) {
            d.remove(b"Metadata");
            d.remove(b"PieceInfo");
        }
    }
}

pub struct Redact;

impl Tool for Redact {
    type Options = RedactOptions;

    fn meta(&self) -> ToolMeta {
        ToolMeta {
            id: "redact",
            category: Category::Security,
            input_mode: InputMode::PerFile,
            accepts: &["pdf"],
            default_suffix: "_censure",
            path_options: &[],
        }
    }

    fn validate(&self, o: &RedactOptions) -> Result<()> {
        if o.zones.is_empty() && o.patterns.is_empty() {
            return Err(Error::InvalidOptions(
                "aucune zone ni recherche à censurer".into(),
            ));
        }
        for p in &o.patterns {
            p.regex()?;
        }
        if !(72..=600).contains(&o.dpi) {
            return Err(Error::InvalidOptions(
                "résolution entre 72 et 600 ppp".into(),
            ));
        }
        let ok = o.zones.iter().all(|z| {
            [z.x, z.y, z.width, z.height].iter().all(|v| v.is_finite())
                && z.page >= 1
                && z.width > 0.0
                && z.height > 0.0
        });
        if ok {
            Ok(())
        } else {
            Err(Error::InvalidOptions("zone de censure invalide".into()))
        }
    }

    fn run(
        &self,
        inputs: &[InputFile],
        o: &RedactOptions,
        ctx: &RunContext<'_>,
    ) -> Result<Vec<Produced>> {
        let mut out = Vec::new();
        for input in inputs {
            let mut zones: Vec<Zone> = o.zones.clone();
            if !o.patterns.is_empty() {
                zones.extend(find(input, &o.patterns)?.into_iter().flat_map(|m| m.zones));
            }
            let (mut docs, warnings) = open_all(std::slice::from_ref(input))?;
            let doc = &mut docs[0];
            let pages = doc.get_pages();
            let mut by_page: BTreeMap<u32, Vec<Zone>> = BTreeMap::new();
            for z in zones {
                by_page.entry(z.page).or_default().push(z);
            }
            let pdfium = raster::init(None)?;
            let pdoc = load(pdfium, input)?;
            let font = doc.add_object(dictionary! { "Type" => "Font", "Subtype" => "Type1", "BaseFont" => "Helvetica", "Encoding" => "WinAnsiEncoding" });
            let mut redacted_pages = HashSet::new();
            let total = by_page.len() as u64;
            for (i, (n, zs)) in by_page.iter().enumerate() {
                ctx.cancel.check()?;
                let count = u32::try_from(pages.len()).unwrap_or(u32::MAX);
                let &pid = pages
                    .get(n)
                    .ok_or(Error::PageOutOfRange { page: *n, count })?;
                let g = page_geometry(doc, pid);
                let idx = PdfPageIndex::try_from(n - 1)
                    .map_err(|_| Error::PageOutOfRange { page: *n, count })?;
                let page = pdoc.pages().get(idx).map_err(|e| Error::MalformedPdf {
                    path: input.path.clone(),
                    detail: e.to_string(),
                })?;
                // Zones en points affichés, légèrement élargies.
                let rects: Vec<[f64; 4]> = zs
                    .iter()
                    .map(|z| {
                        [
                            z.x * g.width - 1.0,
                            z.y * g.height - 1.0,
                            (z.x + z.width) * g.width + 1.0,
                            (z.y + z.height) * g.height + 1.0,
                        ]
                    })
                    .collect();

                // 1. Image de la page, zones noircies dans les pixels.
                let width_px =
                    ((g.width * f64::from(o.dpi) / 72.0).round() as i32).clamp(16, 12_000);
                let cfg = PdfRenderConfig::new()
                    .set_target_width(width_px)
                    .render_form_data(true);
                let mut img = page
                    .render_with_config(&cfg)
                    .and_then(|b| b.as_image())
                    .map_err(|e| Error::Internal(e.to_string()))?
                    .into_rgb8();
                let (iw, ih) = img.dimensions();
                let (sx, sy) = (f64::from(iw) / g.width, f64::from(ih) / g.height);
                for r in &rects {
                    let x0 = (r[0] * sx).floor().max(0.0) as u32;
                    let y0 = (r[1] * sy).floor().max(0.0) as u32;
                    let x1 = ((r[2] * sx).ceil() as u32).min(iw);
                    let y1 = ((r[3] * sy).ceil() as u32).min(ih);
                    for y in y0..y1 {
                        for x in x0..x1 {
                            img.put_pixel(x, y, image::Rgb([0, 0, 0]));
                        }
                    }
                }
                let jpeg = encode_jpeg(&image::DynamicImage::ImageRgb8(img), 90.0)
                    .ok_or_else(|| Error::Internal("encodage JPEG".into()))?;
                let image = doc.add_object(
                    Stream::new(
                        dictionary! { "Type" => "XObject", "Subtype" => "Image", "Width" => i64::from(iw), "Height" => i64::from(ih), "ColorSpace" => "DeviceRGB", "BitsPerComponent" => 8, "Filter" => "DCTDecode" },
                        jpeg,
                    )
                    .with_compression(false),
                );

                // 2. Contenu : l'image, puis le texte conservé (invisible).
                let mut ops = String::from("q ");
                for v in g.display_to_user.0 {
                    fmt_num(&mut ops, v);
                    ops.push(' ');
                }
                ops.push_str("cm q ");
                for v in [g.width, 0.0, 0.0, -g.height, 0.0, g.height] {
                    fmt_num(&mut ops, v);
                    ops.push(' ');
                }
                ops.push_str("cm /LbpPage Do Q\nBT 3 Tr\n");
                let mut body = ops.into_bytes();
                for c in page_chars(&page, &g) {
                    if rects.iter().any(|z| intersects(&c.rect, z)) {
                        continue;
                    }
                    let bytes = crate::tools::sign::win_ansi(&c.text);
                    if bytes.iter().all(|b| *b == b'?' || *b == b' ') {
                        continue;
                    }
                    let size = c.font_size.max(1.0);
                    let natural: f64 = bytes
                        .iter()
                        .map(|b| f64::from(metrics::HELVETICA[usize::from(*b)]))
                        .sum::<f64>()
                        * size
                        / 1000.0;
                    let scale = if natural > 0.0 {
                        (c.rect[2] - c.rect[0]) / natural * 100.0
                    } else {
                        100.0
                    };
                    let mut line = String::from("/F1 ");
                    fmt_num(&mut line, size);
                    line.push_str(" Tf ");
                    fmt_num(&mut line, scale.clamp(1.0, 1000.0));
                    line.push_str(" Tz 1 0 0 -1 ");
                    fmt_num(&mut line, c.rect[0]);
                    line.push(' ');
                    fmt_num(&mut line, c.rect[3] - size * 0.2);
                    line.push_str(" Tm (");
                    body.extend_from_slice(line.as_bytes());
                    for b in bytes {
                        if matches!(b, b'(' | b')' | b'\\') {
                            body.push(b'\\');
                        }
                        body.push(b);
                    }
                    body.extend_from_slice(b") Tj\n");
                }
                body.extend_from_slice(b"ET Q\n");
                let mut content = Stream::new(dictionary! {}, body);
                let _ = content.compress();
                let content = doc.add_object(content);
                if let Ok(d) = doc.get_dictionary_mut(pid) {
                    d.set("Contents", content);
                    d.set("Resources", dictionary! { "XObject" => dictionary! { "LbpPage" => image }, "Font" => dictionary! { "F1" => font } });
                    for k in [&b"Annots"[..], b"StructParents", b"Thumb", b"Group"] {
                        d.remove(k);
                    }
                }
                redacted_pages.insert(pid);
                ctx.progress.report(i as u64 + 1, total);
            }
            drop(pdoc);
            drop_fields_on(doc, &redacted_pages);
            if o.clean_metadata {
                clean_metadata(doc);
            }
            // Les anciens contenus des pages censurées disparaissent ici.
            doc.prune_objects();
            doc.renumber_objects();
            out.push(produce(doc, ctx, file_name(&input.path), warnings)?);
        }
        Ok(out)
    }
}
