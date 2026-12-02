//! Comparer deux PDF : différences de texte mot à mot (ajouts,
//! suppressions, modifications), avec leurs zones sur chaque document, et
//! rapport PDF (liste des différences puis pages de la nouvelle version,
//! différences surlignées).
//!
//! La comparaison visuelle (superposition des rendus) est faite par
//! l'interface, page par page.

use std::time::{Duration, Instant};

use lopdf::{dictionary, Document, Object, ObjectId};
use serde::{Deserialize, Serialize};
use similar::{capture_diff_deadline, Algorithm, DiffOp};

use super::common::{open_all, produce, stem};
use super::redact::Zone;
use super::sign::{pdf_string_literal, win_ansi, wrap_lines, Family};
use crate::content::{add_resources, append_over, free_name};
use crate::error::{Error, Result};
use crate::geometry::page_geometry;
use crate::svg::fmt_num;
use crate::textlayer::{extract, line_rects, Glyph, PageText};
use crate::tool::{Category, InputFile, InputMode, Produced, RunContext, Tool, ToolMeta};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DiffKind {
    Added,
    Removed,
    Changed,
}

/// Une différence. `old_*` : premier document, `new_*` : second. Pour un
/// ajout, `old_page` indique où le texte aurait été (repère de navigation).
#[derive(Debug, Clone, Serialize)]
pub struct Difference {
    pub kind: DiffKind,
    pub old_text: String,
    pub new_text: String,
    pub old_page: Option<u32>,
    pub new_page: Option<u32>,
    pub old_zones: Vec<Zone>,
    pub new_zones: Vec<Zone>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Comparison {
    pub differences: Vec<Difference>,
    pub old_pages: u32,
    pub new_pages: u32,
    /// Le calcul a atteint sa limite de temps : différences approchées.
    pub approximate: bool,
}

struct Word<'a> {
    text: String,
    page: u32,
    glyphs: Vec<&'a Glyph>,
}

fn words(pages: &[PageText]) -> Vec<Word<'_>> {
    let mut out = Vec::new();
    for p in pages {
        let mut cur: Option<Word<'_>> = None;
        for g in &p.glyphs {
            if g.text.trim().is_empty() {
                if let Some(w) = cur.take() {
                    out.push(w);
                }
                continue;
            }
            // Nouvelle ligne sans espace explicite : nouveau mot.
            let breaks = cur
                .as_ref()
                .and_then(|w| w.glyphs.last())
                .is_some_and(|last| {
                    let h = (last.rect[3] - last.rect[1]).max(1.0);
                    (g.rect[1] - last.rect[1]).abs() > h * 0.6 || g.rect[0] < last.rect[0] - h
                });
            if breaks {
                if let Some(w) = cur.take() {
                    out.push(w);
                }
            }
            let w = cur.get_or_insert_with(|| Word {
                text: String::new(),
                page: p.number,
                glyphs: vec![],
            });
            w.text.push_str(&g.text);
            w.glyphs.push(g);
        }
        if let Some(w) = cur.take() {
            out.push(w);
        }
    }
    out
}

fn zones(ws: &[Word<'_>], pages: &[PageText]) -> Vec<Zone> {
    let mut out = Vec::new();
    for w in ws {
        let Some(p) = pages.iter().find(|p| p.number == w.page) else {
            continue;
        };
        for r in line_rects(&w.glyphs) {
            out.push(Zone {
                page: w.page,
                x: r[0] / p.width,
                y: r[1] / p.height,
                width: (r[2] - r[0]) / p.width,
                height: (r[3] - r[1]) / p.height,
            });
        }
    }
    // Fusionne les mots voisins d'une même ligne.
    let mut merged: Vec<Zone> = Vec::new();
    for z in out {
        match merged.last_mut() {
            Some(m)
                if m.page == z.page
                    && (m.y - z.y).abs() < m.height * 0.5
                    && z.x >= m.x
                    && z.x - (m.x + m.width) < 0.05 =>
            {
                let right = (m.x + m.width).max(z.x + z.width);
                let bottom = (m.y + m.height).max(z.y + z.height);
                m.y = m.y.min(z.y);
                m.width = right - m.x;
                m.height = bottom - m.y;
            }
            _ => merged.push(z),
        }
    }
    merged
}

fn join(ws: &[Word<'_>]) -> String {
    ws.iter()
        .map(|w| w.text.as_str())
        .collect::<Vec<_>>()
        .join(" ")
}

/// Compare le texte de deux PDF.
pub fn compare(old: &InputFile, new: &InputFile) -> Result<Comparison> {
    let a = extract(old)?;
    let b = extract(new)?;
    let wa = words(&a);
    let wb = words(&b);
    let ta: Vec<&str> = wa.iter().map(|w| w.text.as_str()).collect();
    let tb: Vec<&str> = wb.iter().map(|w| w.text.as_str()).collect();
    let deadline = Instant::now() + Duration::from_secs(20);
    let ops = capture_diff_deadline(
        Algorithm::Patience,
        &ta,
        0..ta.len(),
        &tb,
        0..tb.len(),
        Some(deadline),
    );
    let approximate = Instant::now() >= deadline;
    let anchor = |ws: &[Word<'_>], i: usize| {
        ws.get(i)
            .or_else(|| ws.get(i.wrapping_sub(1)))
            .map(|w| w.page)
    };
    let mut differences = Vec::new();
    for op in ops {
        let (kind, ra, rb) = match op {
            DiffOp::Equal { .. } => continue,
            DiffOp::Delete {
                old_index,
                old_len,
                new_index,
            } => (
                DiffKind::Removed,
                old_index..old_index + old_len,
                new_index..new_index,
            ),
            DiffOp::Insert {
                old_index,
                new_index,
                new_len,
            } => (
                DiffKind::Added,
                old_index..old_index,
                new_index..new_index + new_len,
            ),
            DiffOp::Replace {
                old_index,
                old_len,
                new_index,
                new_len,
            } => (
                DiffKind::Changed,
                old_index..old_index + old_len,
                new_index..new_index + new_len,
            ),
        };
        let (sa, sb) = (&wa[ra.clone()], &wb[rb.clone()]);
        differences.push(Difference {
            kind,
            old_text: join(sa),
            new_text: join(sb),
            old_page: sa.first().map(|w| w.page).or_else(|| anchor(&wa, ra.start)),
            new_page: sb.first().map(|w| w.page).or_else(|| anchor(&wb, rb.start)),
            old_zones: zones(sa, &a),
            new_zones: zones(sb, &b),
        });
    }
    Ok(Comparison {
        differences,
        old_pages: u32::try_from(a.len()).unwrap_or(u32::MAX),
        new_pages: u32::try_from(b.len()).unwrap_or(u32::MAX),
        approximate,
    })
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct CompareOptions {}

pub struct Compare;

const GREEN: [f64; 3] = [0.55, 0.9, 0.55];
const RED: [f64; 3] = [1.0, 0.55, 0.55];
const ORANGE: [f64; 3] = [1.0, 0.8, 0.4];

fn color_of(kind: DiffKind) -> [f64; 3] {
    match kind {
        DiffKind::Added => GREEN,
        DiffKind::Removed => RED,
        DiffKind::Changed => ORANGE,
    }
}

/// Surligne des zones sur les pages (mode produit : le texte reste lisible).
fn highlight(doc: &mut Document, marks: &[(Zone, [f64; 3])]) -> Result<()> {
    let pages = doc.get_pages();
    let gs = doc.add_object(dictionary! { "Type" => "ExtGState", "BM" => "Multiply" });
    for (n, page) in pages {
        let mine: Vec<_> = marks.iter().filter(|(z, _)| z.page == n).collect();
        if mine.is_empty() {
            continue;
        }
        let g = page_geometry(doc, page);
        let name = free_name(doc, page, b"ExtGState", "LbpCmp");
        add_resources(
            doc,
            page,
            b"ExtGState",
            &[(name.clone(), Object::Reference(gs))],
        )?;
        let mut ops = format!("q /{name} gs ");
        for v in g.display_to_user.0 {
            fmt_num(&mut ops, v);
            ops.push(' ');
        }
        ops.push_str("cm\n");
        for (z, c) in mine {
            for v in c {
                fmt_num(&mut ops, *v);
                ops.push(' ');
            }
            ops.push_str("rg ");
            for v in [
                z.x * g.width - 1.0,
                z.y * g.height - 1.0,
                z.width * g.width + 2.0,
                z.height * g.height + 2.0,
            ] {
                fmt_num(&mut ops, v);
                ops.push(' ');
            }
            ops.push_str("re f\n");
        }
        ops.push_str("Q\n");
        append_over(doc, page, ops.as_bytes())?;
    }
    Ok(())
}

/// Ajoute des pages A4 vides au début du document.
fn insert_front_pages(doc: &mut Document, count: usize) -> Result<Vec<ObjectId>> {
    let root = doc
        .trailer
        .get(b"Root")
        .and_then(Object::as_reference)
        .map_err(|e| Error::Internal(e.to_string()))?;
    let pages_id = doc
        .get_dictionary(root)
        .and_then(|c| c.get(b"Pages"))
        .and_then(Object::as_reference)
        .map_err(|e| Error::Internal(e.to_string()))?;
    let mut ids = Vec::new();
    for _ in 0..count {
        ids.push(doc.add_object(dictionary! {
            "Type" => "Page",
            "Parent" => pages_id,
            "MediaBox" => vec![0.into(), 0.into(), 595.into(), 842.into()],
            "Resources" => dictionary! {},
        }));
    }
    let pages = doc
        .get_dictionary_mut(pages_id)
        .map_err(|e| Error::Internal(e.to_string()))?;
    let mut kids = pages
        .get(b"Kids")
        .and_then(Object::as_array)
        .cloned()
        .unwrap_or_default();
    for (i, id) in ids.iter().enumerate() {
        kids.insert(i, Object::Reference(*id));
    }
    let total = pages.get(b"Count").and_then(Object::as_i64).unwrap_or(0)
        + i64::try_from(count).unwrap_or(0);
    pages.set("Kids", kids);
    pages.set("Count", total);
    Ok(ids)
}

/// Pages de synthèse : une ligne par différence.
fn summary_pages(doc: &mut Document, title: &str, cmp: &Comparison) -> Result<()> {
    struct Line {
        text: Vec<u8>,
        size: f64,
        bold: bool,
        color: [f64; 3],
    }
    let mut lines = vec![
        Line {
            text: win_ansi(title),
            size: 16.0,
            bold: true,
            color: [0.1, 0.1, 0.12],
        },
        Line {
            text: win_ansi(&format!(
                "{} différence(s) de texte{}",
                cmp.differences.len(),
                if cmp.approximate {
                    " (calcul approché : documents très différents)"
                } else {
                    ""
                }
            )),
            size: 10.0,
            bold: false,
            color: [0.35, 0.35, 0.4],
        },
        Line {
            text: vec![],
            size: 8.0,
            bold: false,
            color: [0.0; 3],
        },
    ];
    let clip = |s: &str| {
        if s.chars().count() > 400 {
            format!("{}…", s.chars().take(400).collect::<String>())
        } else {
            s.to_owned()
        }
    };
    for d in &cmp.differences {
        let (label, color) = match d.kind {
            DiffKind::Added => ("Ajouté", [0.1, 0.45, 0.15]),
            DiffKind::Removed => ("Supprimé", [0.65, 0.12, 0.12]),
            DiffKind::Changed => ("Modifié", [0.6, 0.35, 0.0]),
        };
        let page = |p: Option<u32>| p.map_or("-".to_owned(), |n| n.to_string());
        let head = format!("{label} - page {} / {}", page(d.old_page), page(d.new_page));
        lines.push(Line {
            text: win_ansi(&head),
            size: 9.0,
            bold: true,
            color,
        });
        let body = match d.kind {
            DiffKind::Added => format!("+ {}", clip(&d.new_text)),
            DiffKind::Removed => format!("- {}", clip(&d.old_text)),
            DiffKind::Changed => format!("- {}\n+ {}", clip(&d.old_text), clip(&d.new_text)),
        };
        for l in wrap_lines(&body, Family::Helvetica, false, 9.0, 595.0 - 2.0 * 56.0) {
            lines.push(Line {
                text: l,
                size: 9.0,
                bold: false,
                color: [0.15, 0.15, 0.18],
            });
        }
        lines.push(Line {
            text: vec![],
            size: 5.0,
            bold: false,
            color: [0.0; 3],
        });
    }
    // Pagination.
    let mut pages: Vec<Vec<&Line>> = vec![vec![]];
    let mut y = 0.0;
    for l in &lines {
        if y + l.size * 1.3 > 842.0 - 2.0 * 56.0 {
            pages.push(vec![]);
            y = 0.0;
        }
        y += l.size * 1.3;
        if let Some(p) = pages.last_mut() {
            p.push(l);
        }
    }
    let regular = doc.add_object(dictionary! { "Type" => "Font", "Subtype" => "Type1", "BaseFont" => "Helvetica", "Encoding" => "WinAnsiEncoding" });
    let bold = doc.add_object(dictionary! { "Type" => "Font", "Subtype" => "Type1", "BaseFont" => "Helvetica-Bold", "Encoding" => "WinAnsiEncoding" });
    let ids = insert_front_pages(doc, pages.len())?;
    for (id, page) in ids.into_iter().zip(pages) {
        add_resources(
            doc,
            id,
            b"Font",
            &[
                ("F1".into(), Object::Reference(regular)),
                ("F2".into(), Object::Reference(bold)),
            ],
        )?;
        let mut ops = Vec::new();
        let mut y = 842.0 - 56.0;
        for l in page {
            y -= l.size * 1.3;
            if l.text.is_empty() {
                continue;
            }
            let mut s = String::from("BT ");
            for v in l.color {
                fmt_num(&mut s, v);
                s.push(' ');
            }
            s.push_str(if l.bold { "rg /F2 " } else { "rg /F1 " });
            fmt_num(&mut s, l.size);
            s.push_str(" Tf 56 ");
            fmt_num(&mut s, y);
            s.push_str(" Td ");
            ops.extend_from_slice(s.as_bytes());
            ops.extend_from_slice(&pdf_string_literal(&l.text));
            ops.extend_from_slice(b" Tj ET\n");
        }
        append_over(doc, id, &ops)?;
    }
    Ok(())
}

impl Tool for Compare {
    type Options = CompareOptions;

    fn meta(&self) -> ToolMeta {
        ToolMeta {
            id: "compare",
            category: Category::Security,
            input_mode: InputMode::All,
            accepts: &["pdf"],
            default_suffix: "_comparaison",
            path_options: &[],
        }
    }

    fn validate(&self, _: &CompareOptions) -> Result<()> {
        Ok(())
    }

    fn run(
        &self,
        inputs: &[InputFile],
        _: &CompareOptions,
        ctx: &RunContext<'_>,
    ) -> Result<Vec<Produced>> {
        let [old, new] = inputs else {
            return Err(Error::WrongInputCount {
                expected: "deux fichiers",
                got: inputs.len(),
            });
        };
        ctx.progress.report(0, 3);
        let cmp = compare(old, new)?;
        ctx.cancel.check()?;
        ctx.progress.report(1, 3);
        let (mut docs, warnings) = open_all(std::slice::from_ref(new))?;
        let doc = &mut docs[0];
        let marks: Vec<(Zone, [f64; 3])> = cmp
            .differences
            .iter()
            .flat_map(|d| d.new_zones.iter().map(move |z| (*z, color_of(d.kind))))
            .collect();
        highlight(doc, &marks)?;
        let title = format!("Comparaison : {} -> {}", stem(&old.path), stem(&new.path));
        summary_pages(doc, &title, &cmp)?;
        ctx.progress.report(2, 3);
        let mut out = produce(doc, ctx, format!("{}.pdf", stem(&new.path)), warnings)?;
        out.report = serde_json::to_value(serde_json::json!({ "differences": cmp.differences.len(), "approximate": cmp.approximate })).ok();
        ctx.progress.report(3, 3);
        Ok(vec![out])
    }
}
