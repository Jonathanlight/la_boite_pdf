//! Formulaires AcroForm : lecture des champs, remplissage (avec génération
//! des apparences), création de champs et aplatissement.

use std::collections::BTreeMap;

use lopdf::{dictionary, Dictionary, Document, Object, ObjectId, Stream, StringFormat};
use serde::{Deserialize, Serialize};

use crate::content::{add_resources, append_over, free_name};
use crate::error::{Error, Result};
use crate::geometry::page_geometry;
use crate::metrics;
use crate::svg::fmt_num;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FieldKind {
    Text,
    Checkbox,
    Radio,
    List,
    Combo,
    Signature,
    Button,
}

#[derive(Debug, Clone, Serialize)]
pub struct FieldInfo {
    /// Nom complet (`parent.enfant`), clé du remplissage.
    pub name: String,
    pub kind: FieldKind,
    pub page: u32,
    /// Rectangle du widget, en fractions de la page affichée.
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    pub value: Option<String>,
    /// Choix (listes) ou états possibles (boutons radio).
    pub options: Vec<String>,
    /// Valeur « cochée » d'une case ou d'un bouton radio.
    pub on_value: Option<String>,
    pub readonly: bool,
    pub multiline: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum FieldValue {
    Bool(bool),
    Text(String),
    Many(Vec<String>),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NewField {
    pub kind: FieldKind,
    pub name: String,
    pub page: u32,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    #[serde(default)]
    pub options: Vec<String>,
    /// Champ de date : texte avec indication du format.
    #[serde(default)]
    pub date: bool,
}

const FF_READONLY: i64 = 1;
const FF_MULTILINE: i64 = 1 << 12;
const FF_RADIO: i64 = 1 << 15;
const FF_PUSHBUTTON: i64 = 1 << 16;
const FF_COMBO: i64 = 1 << 17;

fn deref<'a>(doc: &'a Document, o: &'a Object) -> Option<&'a Dictionary> {
    match o {
        Object::Dictionary(d) => Some(d),
        Object::Reference(id) => doc.get_dictionary(*id).ok(),
        _ => None,
    }
}

pub fn text_string(o: Option<&Object>) -> Option<String> {
    match o? {
        Object::String(b, _) if b.starts_with(&[0xFE, 0xFF]) => {
            let units: Vec<u16> = b[2..]
                .as_chunks::<2>()
                .0
                .iter()
                .map(|c| u16::from_be_bytes(*c))
                .collect();
            Some(String::from_utf16_lossy(&units))
        }
        Object::String(b, _) => Some(b.iter().map(|&c| c as char).collect()),
        Object::Name(n) => Some(String::from_utf8_lossy(n).into_owned()),
        _ => None,
    }
}

fn pdf_text(s: &str) -> Object {
    if s.is_ascii() {
        return Object::String(s.as_bytes().to_vec(), StringFormat::Literal);
    }
    let mut b = vec![0xFE, 0xFF];
    for u in s.encode_utf16() {
        b.extend_from_slice(&u.to_be_bytes());
    }
    Object::String(b, StringFormat::Hexadecimal)
}

fn acroform_id(doc: &mut Document) -> Result<ObjectId> {
    let root = doc
        .trailer
        .get(b"Root")
        .and_then(Object::as_reference)
        .map_err(|e| Error::Internal(e.to_string()))?;
    let current = doc
        .get_dictionary(root)
        .ok()
        .and_then(|c| c.get(b"AcroForm").ok().cloned());
    let id = match current {
        Some(Object::Reference(id)) => id,
        Some(Object::Dictionary(d)) => {
            let id = doc.add_object(d);
            doc.get_dictionary_mut(root)
                .map_err(|e| Error::Internal(e.to_string()))?
                .set("AcroForm", id);
            id
        }
        _ => {
            let id = doc.add_object(dictionary! { "Fields" => Vec::<Object>::new() });
            doc.get_dictionary_mut(root)
                .map_err(|e| Error::Internal(e.to_string()))?
                .set("AcroForm", id);
            id
        }
    };
    // Polices par défaut des apparences.
    let helv = doc.add_object(dictionary! { "Type" => "Font", "Subtype" => "Type1", "BaseFont" => "Helvetica", "Encoding" => "WinAnsiEncoding" });
    let zadb = doc.add_object(
        dictionary! { "Type" => "Font", "Subtype" => "Type1", "BaseFont" => "ZapfDingbats" },
    );
    let form = doc
        .get_dictionary_mut(id)
        .map_err(|e| Error::Internal(e.to_string()))?;
    let mut dr = match form.get(b"DR") {
        Ok(Object::Dictionary(d)) => d.clone(),
        _ => Dictionary::new(),
    };
    let mut fonts = match dr.get(b"Font") {
        Ok(Object::Dictionary(d)) => d.clone(),
        _ => Dictionary::new(),
    };
    if fonts.get(b"Helv").is_err() {
        fonts.set("Helv", helv);
    }
    if fonts.get(b"ZaDb").is_err() {
        fonts.set("ZaDb", zadb);
    }
    dr.set("Font", fonts);
    form.set("DR", dr);
    if form.get(b"DA").is_err() {
        form.set("DA", Object::string_literal("/Helv 0 Tf 0 g"));
    }
    Ok(id)
}

/// Champ terminal : nom complet, dictionnaire fusionné des attributs hérités,
/// widgets.
struct Terminal {
    name: String,
    id: ObjectId,
    ft: Vec<u8>,
    flags: i64,
    widgets: Vec<ObjectId>,
}

fn walk(
    doc: &Document,
    id: ObjectId,
    prefix: &str,
    ft: Option<Vec<u8>>,
    flags: i64,
    depth: usize,
    out: &mut Vec<Terminal>,
) {
    if depth > 32 {
        return;
    }
    let Ok(d) = doc.get_dictionary(id) else {
        return;
    };
    let part = text_string(d.get(b"T").ok());
    let name = match (&part, prefix.is_empty()) {
        (Some(p), true) => p.clone(),
        (Some(p), false) => format!("{prefix}.{p}"),
        (None, _) => prefix.to_owned(),
    };
    let ft = d
        .get(b"FT")
        .and_then(Object::as_name)
        .ok()
        .map(<[u8]>::to_vec)
        .or(ft);
    let flags = d.get(b"Ff").and_then(Object::as_i64).unwrap_or(flags);
    let kids: Vec<ObjectId> = d
        .get(b"Kids")
        .and_then(Object::as_array)
        .map(|a| a.iter().filter_map(|o| o.as_reference().ok()).collect())
        .unwrap_or_default();
    // Enfants avec nom propre : sous-champs ; sinon : widgets de ce champ.
    let field_kids: Vec<ObjectId> = kids
        .iter()
        .copied()
        .filter(|k| doc.get_dictionary(*k).is_ok_and(|kd| kd.get(b"T").is_ok()))
        .collect();
    if !field_kids.is_empty() {
        for k in field_kids {
            walk(doc, k, &name, ft.clone(), flags, depth + 1, out);
        }
        return;
    }
    let widgets = if kids.is_empty() { vec![id] } else { kids };
    if let Some(ft) = ft {
        out.push(Terminal {
            name,
            id,
            ft,
            flags,
            widgets,
        });
    }
}

fn terminals(doc: &Document) -> Vec<Terminal> {
    let Some(acro) = doc
        .catalog()
        .ok()
        .and_then(|c| c.get(b"AcroForm").ok())
        .and_then(|o| deref(doc, o))
    else {
        return vec![];
    };
    let fields: Vec<ObjectId> = acro
        .get(b"Fields")
        .and_then(Object::as_array)
        .map(|a| a.iter().filter_map(|o| o.as_reference().ok()).collect())
        .unwrap_or_default();
    let mut out = Vec::new();
    for f in fields {
        walk(doc, f, "", None, 0, 0, &mut out);
    }
    out
}

fn kind_of(t: &Terminal) -> FieldKind {
    match t.ft.as_slice() {
        b"Tx" => FieldKind::Text,
        b"Sig" => FieldKind::Signature,
        b"Ch" if t.flags & FF_COMBO != 0 => FieldKind::Combo,
        b"Ch" => FieldKind::List,
        b"Btn" if t.flags & FF_PUSHBUTTON != 0 => FieldKind::Button,
        b"Btn" if t.flags & FF_RADIO != 0 => FieldKind::Radio,
        _ => FieldKind::Checkbox,
    }
}

/// États « activés » d'un widget de case ou de bouton radio.
fn on_state(doc: &Document, widget: ObjectId) -> Option<String> {
    let w = doc.get_dictionary(widget).ok()?;
    let ap = deref(doc, w.get(b"AP").ok()?)?;
    let n = deref(doc, ap.get(b"N").ok()?)?;
    n.iter()
        .map(|(k, _)| String::from_utf8_lossy(k).into_owned())
        .find(|k| k != "Off")
}

fn widget_rect(doc: &Document, widget: ObjectId) -> Option<[f64; 4]> {
    let r: Vec<f64> = doc
        .get_dictionary(widget)
        .ok()?
        .get(b"Rect")
        .and_then(Object::as_array)
        .ok()?
        .iter()
        .filter_map(|o| o.as_float().ok().map(f64::from))
        .collect();
    let [a, b, c, d] = r[..] else { return None };
    Some([a.min(c), b.min(d), a.max(c), b.max(d)])
}

fn widget_page(
    doc: &Document,
    widget: ObjectId,
    pages: &BTreeMap<u32, ObjectId>,
) -> Option<(u32, ObjectId)> {
    if let Some(p) = doc
        .get_dictionary(widget)
        .ok()
        .and_then(|w| w.get(b"P").and_then(Object::as_reference).ok())
    {
        if let Some((n, _)) = pages.iter().find(|(_, id)| **id == p) {
            return Some((*n, p));
        }
    }
    // Sans /P : on cherche le widget dans les annotations des pages.
    pages.iter().find_map(|(n, pid)| {
        let annots = doc.get_dictionary(*pid).ok()?.get(b"Annots").ok()?;
        let arr = match annots {
            Object::Reference(id) => doc.get_object(*id).ok()?.as_array().ok()?,
            other => other.as_array().ok()?,
        };
        arr.iter()
            .any(|o| o.as_reference().ok() == Some(widget))
            .then_some((*n, *pid))
    })
}

pub fn list_fields(doc: &Document) -> Vec<FieldInfo> {
    let pages = doc.get_pages();
    let mut out = Vec::new();
    for t in terminals(doc) {
        let kind = kind_of(&t);
        let field = doc.get_dictionary(t.id).ok();
        let value = field.and_then(|f| text_string(f.get(b"V").ok()));
        let options: Vec<String> = match kind {
            FieldKind::List | FieldKind::Combo => field
                .and_then(|f| f.get(b"Opt").and_then(Object::as_array).ok())
                .map(|a| {
                    a.iter()
                        .filter_map(|o| match o {
                            Object::Array(pair) => text_string(pair.get(1)),
                            other => text_string(Some(other)),
                        })
                        .collect()
                })
                .unwrap_or_default(),
            FieldKind::Radio => t.widgets.iter().filter_map(|w| on_state(doc, *w)).collect(),
            _ => vec![],
        };
        for w in &t.widgets {
            let (Some((n, pid)), Some(r)) = (widget_page(doc, *w, &pages), widget_rect(doc, *w))
            else {
                continue;
            };
            let g = page_geometry(doc, pid);
            let Some(inv) = g.display_to_user.invert() else {
                continue;
            };
            let pts = [(r[0], r[1]), (r[2], r[3])].map(|(x, y)| inv.apply(x, y));
            let (x0, x1) = (pts[0].0.min(pts[1].0), pts[0].0.max(pts[1].0));
            let (y0, y1) = (pts[0].1.min(pts[1].1), pts[0].1.max(pts[1].1));
            out.push(FieldInfo {
                name: t.name.clone(),
                kind,
                page: n,
                x: x0 / g.width,
                y: y0 / g.height,
                width: (x1 - x0) / g.width,
                height: (y1 - y0) / g.height,
                value: value.clone(),
                options: options.clone(),
                on_value: if matches!(kind, FieldKind::Checkbox | FieldKind::Radio) {
                    on_state(doc, *w)
                } else {
                    None
                },
                readonly: t.flags & FF_READONLY != 0,
                multiline: t.flags & FF_MULTILINE != 0,
            });
        }
    }
    out
}

/// Apparence d'un champ texte : `text` dans une boîte `w × h`.
fn text_appearance(
    doc: &mut Document,
    text: &str,
    w: f64,
    h: f64,
    multiline: bool,
    size: f64,
) -> ObjectId {
    let size = if size > 0.0 {
        size
    } else {
        (h * 0.65).clamp(6.0, 14.0)
    };
    let mut ops = String::from("/Tx BMC q 1 1 ");
    fmt_num(&mut ops, (w - 2.0).max(0.0));
    ops.push(' ');
    fmt_num(&mut ops, (h - 2.0).max(0.0));
    ops.push_str(" re W n BT /Helv ");
    fmt_num(&mut ops, size);
    ops.push_str(" Tf 0 g\n");
    let mut body = ops.into_bytes();
    let lines: Vec<String> = if multiline {
        wrap(text, w - 4.0, size)
    } else {
        vec![text.replace('\n', " ")]
    };
    let mut y = if multiline {
        h - 2.0 - size
    } else {
        (h - size * 0.72) / 2.0
    };
    for line in lines {
        let mut pos = String::from("1 0 0 1 2 ");
        fmt_num(&mut pos, y);
        pos.push_str(" Tm (");
        body.extend_from_slice(pos.as_bytes());
        for b in crate::tools::sign::win_ansi(&line) {
            if matches!(b, b'(' | b')' | b'\\') {
                body.push(b'\\');
            }
            body.push(b);
        }
        body.extend_from_slice(b") Tj\n");
        y -= size * 1.15;
        if y < 0.0 {
            break;
        }
    }
    body.extend_from_slice(b"ET Q EMC\n");
    let bbox: Vec<Object> = [0.0, 0.0, w, h]
        .iter()
        .map(|v| Object::Real(*v as f32))
        .collect();
    let helv = doc.add_object(dictionary! { "Type" => "Font", "Subtype" => "Type1", "BaseFont" => "Helvetica", "Encoding" => "WinAnsiEncoding" });
    doc.add_object(Stream::new(dictionary! { "Type" => "XObject", "Subtype" => "Form", "BBox" => bbox, "Resources" => dictionary! { "Font" => dictionary! { "Helv" => helv } } }, body))
}

fn wrap(text: &str, width: f64, size: f64) -> Vec<String> {
    let measure = |s: &str| {
        crate::tools::sign::win_ansi(s)
            .iter()
            .map(|b| f64::from(metrics::HELVETICA[usize::from(*b)]))
            .sum::<f64>()
            * size
            / 1000.0
    };
    let mut lines = Vec::new();
    for para in text.split('\n') {
        let mut line = String::new();
        for word in para.split(' ') {
            let candidate = if line.is_empty() {
                word.to_owned()
            } else {
                format!("{line} {word}")
            };
            if measure(&candidate) > width && !line.is_empty() {
                lines.push(std::mem::take(&mut line));
                line = word.to_owned();
            } else {
                line = candidate;
            }
        }
        lines.push(line);
    }
    lines
}

/// Taille de police du DA (`/Helv 10 Tf`), 0 = automatique.
fn da_size(doc: &Document, field: ObjectId) -> f64 {
    doc.get_dictionary(field)
        .ok()
        .and_then(|f| text_string(f.get(b"DA").ok()))
        .and_then(|da| {
            let parts: Vec<&str> = da.split_whitespace().collect();
            parts
                .iter()
                .position(|p| *p == "Tf")
                .and_then(|i| parts.get(i.wrapping_sub(1))?.parse().ok())
        })
        .unwrap_or(0.0)
}

/// Remplit les champs. Clés : noms complets ; valeurs : texte, case cochée
/// (vrai/faux), choix multiples.
pub fn fill(doc: &mut Document, values: &BTreeMap<String, FieldValue>) -> Result<Vec<String>> {
    let mut unknown: Vec<String> = values.keys().cloned().collect();
    for t in terminals(doc) {
        let Some(v) = values.get(&t.name) else {
            continue;
        };
        unknown.retain(|n| n != &t.name);
        if t.flags & FF_READONLY != 0 {
            continue;
        }
        match kind_of(&t) {
            FieldKind::Text | FieldKind::Combo | FieldKind::List => {
                let text = match v {
                    FieldValue::Text(s) => s.clone(),
                    FieldValue::Many(m) => m.join(", "),
                    FieldValue::Bool(b) => b.to_string(),
                };
                let value = match (kind_of(&t), v) {
                    (FieldKind::List, FieldValue::Many(m)) => {
                        Object::Array(m.iter().map(|s| pdf_text(s)).collect())
                    }
                    _ => pdf_text(&text),
                };
                let size = da_size(doc, t.id);
                if let Ok(f) = doc.get_dictionary_mut(t.id) {
                    f.set("V", value);
                }
                for w in &t.widgets {
                    let Some(r) = widget_rect(doc, *w) else {
                        continue;
                    };
                    let ap = text_appearance(
                        doc,
                        &text,
                        r[2] - r[0],
                        r[3] - r[1],
                        t.flags & FF_MULTILINE != 0,
                        size,
                    );
                    if let Ok(wd) = doc.get_dictionary_mut(*w) {
                        wd.set("AP", dictionary! { "N" => ap });
                    }
                }
            }
            FieldKind::Checkbox => {
                let checked = match v {
                    FieldValue::Bool(b) => *b,
                    FieldValue::Text(s) => !s.is_empty() && s != "Off" && s != "false",
                    FieldValue::Many(m) => !m.is_empty(),
                };
                for w in &t.widgets {
                    let on = on_state(doc, *w).unwrap_or_else(|| "Yes".into());
                    let state = Object::Name(if checked {
                        on.into_bytes()
                    } else {
                        b"Off".to_vec()
                    });
                    if let Ok(wd) = doc.get_dictionary_mut(*w) {
                        wd.set("AS", state.clone());
                    }
                    if let Ok(f) = doc.get_dictionary_mut(t.id) {
                        f.set("V", state);
                    }
                }
            }
            FieldKind::Radio => {
                let chosen = match v {
                    FieldValue::Text(s) => s.clone(),
                    _ => continue,
                };
                for w in &t.widgets {
                    let on = on_state(doc, *w).unwrap_or_default();
                    let state = if on == chosen {
                        on.into_bytes()
                    } else {
                        b"Off".to_vec()
                    };
                    if let Ok(wd) = doc.get_dictionary_mut(*w) {
                        wd.set("AS", Object::Name(state));
                    }
                }
                if let Ok(f) = doc.get_dictionary_mut(t.id) {
                    f.set("V", Object::Name(chosen.into_bytes()));
                }
            }
            FieldKind::Signature | FieldKind::Button => {}
        }
    }
    let id = acroform_id(doc)?;
    if let Ok(f) = doc.get_dictionary_mut(id) {
        f.set("NeedAppearances", false);
    }
    Ok(unknown)
}

fn check_appearances(doc: &mut Document, w: f64, h: f64, radio: bool) -> (ObjectId, ObjectId) {
    let bbox: Vec<Object> = [0.0, 0.0, w, h]
        .iter()
        .map(|v| Object::Real(*v as f32))
        .collect();
    let mut frame = String::from("0.5 w 0 G ");
    if radio {
        let (cx, cy, r) = (w / 2.0, h / 2.0, w.min(h) / 2.0 - 0.75);
        let k = 0.5523 * r;
        frame.push_str(&format!("{} {} m {} {} {} {} {} {} c {} {} {} {} {} {} c {} {} {} {} {} {} c {} {} {} {} {} {} c S\n",
            cx + r, cy, cx + r, cy + k, cx + k, cy + r, cx, cy + r, cx - k, cy + r, cx - r, cy + k, cx - r, cy, cx - r, cy - k, cx - k, cy - r, cx, cy - r, cx + k, cy - r, cx + r, cy - k, cx + r, cy));
    } else {
        frame.push_str(&format!("0.75 0.75 {} {} re S\n", w - 1.5, h - 1.5));
    }
    let mark = if radio {
        let (cx, cy, r) = (w / 2.0, h / 2.0, w.min(h) / 4.0);
        let k = 0.5523 * r;
        format!("0 g {} {} m {} {} {} {} {} {} c {} {} {} {} {} {} c {} {} {} {} {} {} c {} {} {} {} {} {} c f\n",
            cx + r, cy, cx + r, cy + k, cx + k, cy + r, cx, cy + r, cx - k, cy + r, cx - r, cy + k, cx - r, cy, cx - r, cy - k, cx - k, cy - r, cx, cy - r, cx + k, cy - r, cx + r, cy - k, cx + r, cy)
    } else {
        format!(
            "0 g 1.2 w {} {} m {} {} l {} {} l S\n",
            w * 0.2,
            h * 0.5,
            w * 0.42,
            h * 0.25,
            w * 0.8,
            h * 0.78
        )
    };
    let off = doc.add_object(Stream::new(
        dictionary! { "Type" => "XObject", "Subtype" => "Form", "BBox" => bbox.clone() },
        frame.clone().into_bytes(),
    ));
    let on = doc.add_object(Stream::new(
        dictionary! { "Type" => "XObject", "Subtype" => "Form", "BBox" => bbox },
        (frame + &mark).into_bytes(),
    ));
    (on, off)
}

/// Crée des champs. Les boutons radio de même nom forment un groupe.
pub fn create(doc: &mut Document, fields: &[NewField]) -> Result<()> {
    let form_id = acroform_id(doc)?;
    let pages = doc.get_pages();
    let count = u32::try_from(pages.len()).unwrap_or(u32::MAX);
    let mut radio_groups: BTreeMap<String, (ObjectId, Vec<Object>)> = BTreeMap::new();
    let mut new_fields: Vec<Object> = Vec::new();
    for f in fields {
        if f.name.trim().is_empty() || f.width <= 0.0 || f.height <= 0.0 {
            return Err(Error::InvalidOptions(
                "champ sans nom ou de taille nulle".into(),
            ));
        }
        let &pid = pages.get(&f.page).ok_or(Error::PageOutOfRange {
            page: f.page,
            count,
        })?;
        let g = page_geometry(doc, pid);
        let corners = [
            (f.x * g.width, f.y * g.height),
            ((f.x + f.width) * g.width, (f.y + f.height) * g.height),
        ]
        .map(|(x, y)| g.display_to_user.apply(x, y));
        let rect = [
            corners[0].0.min(corners[1].0),
            corners[0].1.min(corners[1].1),
            corners[0].0.max(corners[1].0),
            corners[0].1.max(corners[1].1),
        ];
        let (w, h) = (rect[2] - rect[0], rect[3] - rect[1]);
        let rect_obj: Vec<Object> = rect.iter().map(|v| Object::Real(*v as f32)).collect();
        let mut widget = dictionary! {
            "Type" => "Annot",
            "Subtype" => "Widget",
            "Rect" => rect_obj,
            "F" => 4,
            "P" => pid,
            "MK" => dictionary! { "BC" => vec![Object::Real(0.6), Object::Real(0.6), Object::Real(0.6)] },
        };
        match f.kind {
            FieldKind::Text | FieldKind::List | FieldKind::Combo => {
                widget.set(
                    "FT",
                    if f.kind == FieldKind::Text {
                        "Tx"
                    } else {
                        "Ch"
                    },
                );
                widget.set("DA", Object::string_literal("/Helv 0 Tf 0 g"));
                if f.kind != FieldKind::Text {
                    widget.set(
                        "Opt",
                        f.options.iter().map(|o| pdf_text(o)).collect::<Vec<_>>(),
                    );
                    if f.kind == FieldKind::Combo {
                        widget.set("Ff", FF_COMBO);
                    }
                }
                if f.date {
                    widget.set("TU", pdf_text("Date (jj/mm/aaaa)"));
                }
                let ap = text_appearance(doc, "", w, h, false, 0.0);
                widget.set("AP", dictionary! { "N" => ap });
            }
            FieldKind::Checkbox | FieldKind::Radio => {
                let radio = f.kind == FieldKind::Radio;
                let (on, off) = check_appearances(doc, w, h, radio);
                let state = if radio {
                    f.options
                        .first()
                        .cloned()
                        .unwrap_or_else(|| format!("Choix{}", new_fields.len() + 1))
                } else {
                    "Yes".into()
                };
                let mut n = Dictionary::new();
                n.set(state.into_bytes(), on);
                n.set("Off", off);
                widget.set("AP", dictionary! { "N" => n });
                widget.set("AS", "Off");
                if !radio {
                    widget.set("FT", "Btn");
                }
            }
            FieldKind::Signature => {
                widget.set("FT", "Sig");
            }
            FieldKind::Button => {
                return Err(Error::InvalidOptions(
                    "type de champ non pris en charge".into(),
                ))
            }
        }
        if f.kind == FieldKind::Radio {
            let parent = match radio_groups.get(&f.name) {
                Some((p, _)) => *p,
                None => {
                    let p = doc.add_object(dictionary! { "FT" => "Btn", "Ff" => FF_RADIO | (1 << 14), "T" => pdf_text(&f.name), "Kids" => Vec::<Object>::new() });
                    radio_groups.insert(f.name.clone(), (p, vec![]));
                    new_fields.push(Object::Reference(p));
                    p
                }
            };
            widget.set("Parent", parent);
            let wid = doc.add_object(widget);
            if let Some((_, kids)) = radio_groups.get_mut(&f.name) {
                kids.push(Object::Reference(wid));
            }
            add_annot(doc, pid, wid)?;
        } else {
            widget.set("T", pdf_text(&f.name));
            let wid = doc.add_object(widget);
            new_fields.push(Object::Reference(wid));
            add_annot(doc, pid, wid)?;
        }
    }
    for (p, kids) in radio_groups.into_values() {
        if let Ok(d) = doc.get_dictionary_mut(p) {
            d.set("Kids", kids);
        }
    }
    let form = doc
        .get_dictionary_mut(form_id)
        .map_err(|e| Error::Internal(e.to_string()))?;
    let mut all = form
        .get(b"Fields")
        .and_then(Object::as_array)
        .cloned()
        .unwrap_or_default();
    all.extend(new_fields);
    form.set("Fields", all);
    Ok(())
}

fn add_annot(doc: &mut Document, page: ObjectId, widget: ObjectId) -> Result<()> {
    let current = doc
        .get_dictionary(page)
        .ok()
        .and_then(|p| p.get(b"Annots").ok().cloned());
    let mut arr = match current {
        Some(Object::Reference(id)) => doc
            .get_object(id)
            .and_then(Object::as_array)
            .cloned()
            .unwrap_or_default(),
        Some(Object::Array(a)) => a,
        _ => vec![],
    };
    arr.push(Object::Reference(widget));
    doc.get_dictionary_mut(page)
        .map_err(|e| Error::Internal(e.to_string()))?
        .set("Annots", arr);
    Ok(())
}

/// Aplatit le formulaire : chaque widget visible est dessiné dans le
/// contenu de sa page, puis les champs sont retirés.
pub fn flatten(doc: &mut Document) -> Result<()> {
    let pages = doc.get_pages();
    for t in terminals(doc) {
        for w in &t.widgets {
            let Some((_, pid)) = widget_page(doc, *w, &pages) else {
                continue;
            };
            let Some(r) = widget_rect(doc, *w) else {
                continue;
            };
            let Ok(wd) = doc.get_dictionary(*w).cloned() else {
                continue;
            };
            let hidden = wd
                .get(b"F")
                .and_then(Object::as_i64)
                .is_ok_and(|f| f & 2 != 0);
            let ap = wd
                .get(b"AP")
                .ok()
                .and_then(|o| deref(doc, o))
                .and_then(|ap| ap.get(b"N").ok().cloned());
            let stream = match ap {
                Some(Object::Reference(id))
                    if doc.get_object(id).is_ok_and(|o| o.as_stream().is_ok()) =>
                {
                    Some(id)
                }
                Some(o) => deref(doc, &o).and_then(|states| {
                    let state = wd.get(b"AS").and_then(Object::as_name).ok()?;
                    states.get(state).and_then(Object::as_reference).ok()
                }),
                None => None,
            };
            if hidden {
                continue;
            }
            let Some(stream) = stream else { continue };
            let bbox: Vec<f64> = doc
                .get_object(stream)
                .ok()
                .and_then(|o| o.as_stream().ok())
                .and_then(|s| s.dict.get(b"BBox").and_then(Object::as_array).ok())
                .map(|a| {
                    a.iter()
                        .filter_map(|o| o.as_float().ok().map(f64::from))
                        .collect()
                })
                .unwrap_or_default();
            let [bx0, by0, bx1, by1] = bbox[..] else {
                continue;
            };
            let (bw, bh) = ((bx1 - bx0).max(0.001), (by1 - by0).max(0.001));
            let name = free_name(doc, pid, b"XObject", "LbpFld");
            add_resources(
                doc,
                pid,
                b"XObject",
                &[(name.clone(), Object::Reference(stream))],
            )?;
            let mut ops = String::from("q ");
            for v in [
                (r[2] - r[0]) / bw,
                0.0,
                0.0,
                (r[3] - r[1]) / bh,
                r[0] - bx0 * (r[2] - r[0]) / bw,
                r[1] - by0 * (r[3] - r[1]) / bh,
            ] {
                fmt_num(&mut ops, v);
                ops.push(' ');
            }
            ops.push_str(&format!("cm /{name} Do Q\n"));
            append_over(doc, pid, ops.as_bytes())?;
        }
        // Retire les widgets des annotations de leurs pages.
        for w in &t.widgets {
            if let Some((_, pid)) = widget_page(doc, *w, &pages) {
                let annots = doc
                    .get_dictionary(pid)
                    .ok()
                    .and_then(|p| p.get(b"Annots").ok().cloned());
                let arr = match annots {
                    Some(Object::Reference(id)) => doc
                        .get_object(id)
                        .and_then(Object::as_array)
                        .cloned()
                        .unwrap_or_default(),
                    Some(Object::Array(a)) => a,
                    _ => vec![],
                };
                let kept: Vec<Object> = arr
                    .into_iter()
                    .filter(|o| o.as_reference().ok() != Some(*w))
                    .collect();
                if let Ok(p) = doc.get_dictionary_mut(pid) {
                    if kept.is_empty() {
                        p.remove(b"Annots");
                    } else {
                        p.set("Annots", kept);
                    }
                }
            }
        }
    }
    if let Ok(root) = doc.trailer.get(b"Root").and_then(Object::as_reference) {
        if let Ok(c) = doc.get_dictionary_mut(root) {
            c.remove(b"AcroForm");
        }
    }
    Ok(())
}
