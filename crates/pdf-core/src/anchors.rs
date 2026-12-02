//! Repérage des emplacements de signature probables, pour l'aimantage :
//! champs de signature AcroForm, traits horizontaux (« ______ » dessinés
//! ou tapés) et libellés (« Signature », « Lu et approuvé »…).
//!
//! Les rectangles sont renvoyés en fractions de la page affichée, origine
//! en haut à gauche : le même repère que les placements de `sign`.

use lopdf::{Document, Object, ObjectId};
use pdfium_render::prelude::*;
use serde::Serialize;

use crate::document;
use crate::error::{Error, Result};
use crate::geometry::{page_geometry, PageGeometry};
use crate::raster;
use crate::tool::InputFile;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum AnchorKind {
    /// Champ de signature AcroForm.
    Field,
    /// Trait horizontal, sur lequel poser une signature.
    Line,
    /// Libellé (« Signature », « Lu et approuvé »…), à côté duquel signer.
    Label,
    /// Petit carré dessiné : case à cocher probable (formulaires).
    Square,
}

#[derive(Debug, Clone, Serialize)]
pub struct Anchor {
    pub kind: AnchorKind,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    /// Texte trouvé, pour les libellés.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
}

const LABELS: &[&str] = &[
    "signature",
    "lu et approuvé",
    "bon pour accord",
    "le signataire",
    "signé",
    "signed",
    "sign here",
];
const MAX_ANCHORS: usize = 60;

/// Rectangle utilisateur PDF (x0, y0, x1, y1) → fractions affichées.
fn to_display(g: &PageGeometry, r: [f64; 4]) -> Option<(f64, f64, f64, f64)> {
    let inv = g.display_to_user.invert()?;
    let corners =
        [(r[0], r[1]), (r[2], r[1]), (r[0], r[3]), (r[2], r[3])].map(|(x, y)| inv.apply(x, y));
    let xs = corners.map(|c| c.0);
    let ys = corners.map(|c| c.1);
    let (u0, u1) = (
        xs.iter().copied().fold(f64::MAX, f64::min),
        xs.iter().copied().fold(f64::MIN, f64::max),
    );
    let (v0, v1) = (
        ys.iter().copied().fold(f64::MAX, f64::min),
        ys.iter().copied().fold(f64::MIN, f64::max),
    );
    if g.width <= 0.0 || g.height <= 0.0 {
        return None;
    }
    Some((
        u0 / g.width,
        v0 / g.height,
        (u1 - u0) / g.width,
        (v1 - v0) / g.height,
    ))
}

fn push(
    out: &mut Vec<Anchor>,
    g: &PageGeometry,
    kind: AnchorKind,
    r: [f64; 4],
    text: Option<String>,
) {
    if out.len() >= MAX_ANCHORS {
        return;
    }
    if let Some((x, y, width, height)) = to_display(g, r) {
        out.push(Anchor {
            kind,
            x,
            y,
            width,
            height,
            text,
        });
    }
}

fn is_sig_field(doc: &Document, widget: &lopdf::Dictionary) -> bool {
    let ft = |d: &lopdf::Dictionary| {
        d.get(b"FT")
            .and_then(Object::as_name)
            .is_ok_and(|n| n == b"Sig")
    };
    if ft(widget) {
        return true;
    }
    widget
        .get(b"Parent")
        .and_then(Object::as_reference)
        .ok()
        .and_then(|id| doc.get_dictionary(id).ok())
        .is_some_and(ft)
}

fn signature_fields(doc: &Document, page: ObjectId, g: &PageGeometry, out: &mut Vec<Anchor>) {
    let Ok(annots) = doc
        .get_dictionary(page)
        .and_then(|p| p.get(b"Annots"))
        .and_then(|a| match a {
            Object::Reference(id) => doc.get_object(*id).and_then(Object::as_array),
            other => other.as_array(),
        })
    else {
        return;
    };
    for annot in annots.iter().filter_map(|o| o.as_reference().ok()) {
        let Ok(d) = doc.get_dictionary(annot) else {
            continue;
        };
        if !is_sig_field(doc, d) {
            continue;
        }
        let rect: Vec<f64> = d
            .get(b"Rect")
            .and_then(Object::as_array)
            .map(|a| {
                a.iter()
                    .filter_map(|o| o.as_float().ok().map(f64::from))
                    .collect()
            })
            .unwrap_or_default();
        if let [a, b, c, e] = rect[..] {
            push(
                out,
                g,
                AnchorKind::Field,
                [a.min(c), b.min(e), a.max(c), b.max(e)],
                None,
            );
        }
    }
}

fn rect_of(r: &PdfRect) -> [f64; 4] {
    [
        f64::from(r.left().value),
        f64::from(r.bottom().value),
        f64::from(r.right().value),
        f64::from(r.top().value),
    ]
}

pub fn detect(input: &InputFile, page_number: u32) -> Result<Vec<Anchor>> {
    let pdf = document::open(input)?;
    let pages = pdf.doc.get_pages();
    let count = u32::try_from(pages.len()).unwrap_or(u32::MAX);
    let page_id = *pages.get(&page_number).ok_or(Error::PageOutOfRange {
        page: page_number,
        count,
    })?;
    let g = page_geometry(&pdf.doc, page_id);
    let mut out = Vec::new();
    signature_fields(&pdf.doc, page_id, &g, &mut out);

    let pdfium = raster::init(None)?;
    let password = input.password.as_ref().map(|p| p.expose());
    let doc = pdfium
        .load_pdf_from_file(&input.path, password)
        .map_err(|e| Error::MalformedPdf {
            path: input.path.clone(),
            detail: e.to_string(),
        })?;
    let index = PdfPageIndex::try_from(page_number - 1).map_err(|_| Error::PageOutOfRange {
        page: page_number,
        count,
    })?;
    let page = doc.pages().get(index).map_err(|e| Error::MalformedPdf {
        path: input.path.clone(),
        detail: e.to_string(),
    })?;

    // Traits dessinés : longs et très fins.
    for obj in page.objects().iter() {
        if obj.object_type() != PdfPageObjectType::Path {
            continue;
        }
        let Ok(bounds) = obj.bounds() else { continue };
        let r = rect_of(&bounds.to_rect());
        let (w, h) = (r[2] - r[0], r[3] - r[1]);
        if w >= 60.0 && h <= 3.0 {
            push(&mut out, &g, AnchorKind::Line, r, None);
        } else if (6.0..=24.0).contains(&w) && (w - h).abs() <= 1.5 {
            push(&mut out, &g, AnchorKind::Square, r, None);
        }
    }

    if let Ok(text) = page.text() {
        let options = PdfSearchOptions::new().match_case(false);
        // Traits tapés au clavier.
        if let Ok(search) = text.search("_____", &options) {
            for segments in search.iter(PdfSearchDirection::SearchForward) {
                for seg in segments.iter() {
                    push(&mut out, &g, AnchorKind::Line, rect_of(&seg.bounds()), None);
                }
            }
        }
        for label in LABELS {
            let Ok(search) = text.search(label, &options) else {
                continue;
            };
            for segments in search.iter(PdfSearchDirection::SearchForward) {
                for seg in segments.iter() {
                    push(
                        &mut out,
                        &g,
                        AnchorKind::Label,
                        rect_of(&seg.bounds()),
                        Some(seg.text()),
                    );
                }
            }
        }
    }
    Ok(out)
}
