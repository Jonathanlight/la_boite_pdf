//! Conversion PDF → PDF/A (niveaux 1b, 2b, 3b) et contrôle de conformité.
//!
//! Corrigé automatiquement : polices non incorporées (Liberation), profil
//! de sortie sRGB, métadonnées XMP synchronisées avec /Info, identifiant
//! du fichier, actions et scripts interdits, pièces jointes (1b, 2b),
//! drapeaux et apparences des annotations, interpolation d'images,
//! fonctions de transfert, filtre LZW, champs XFA.
//!
//! Non corrigé (la conversion échoue avec la liste des causes) :
//! transparence en 1b, contenu optionnel et JPEG 2000 en 1b, couleurs CMJN
//! sans profil, polices à symboles ou composites non incorporées.
//!
//! Le contrôle ne remplace pas un validateur complet (veraPDF) : il couvre
//! les règles que la conversion touche. La CI valide des sorties avec
//! veraPDF.

mod fonts;
pub mod icc;

use std::time::SystemTime;

use lopdf::content::Content;
use lopdf::{dictionary, Dictionary, Document, Object, ObjectId, Stream, StringFormat};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Level {
    #[serde(rename = "1b")]
    A1b,
    #[serde(rename = "2b")]
    A2b,
    #[serde(rename = "3b")]
    A3b,
}

impl Level {
    fn part(self) -> u8 {
        match self {
            Level::A1b => 1,
            Level::A2b => 2,
            Level::A3b => 3,
        }
    }
}

/// Ce que la conversion a modifié ou retiré.
#[derive(Debug, Clone, Default, Serialize)]
pub struct Report {
    pub level: String,
    pub fonts_embedded: Vec<String>,
    pub removed: Vec<String>,
    pub fixed: Vec<String>,
    /// Points non conformes restants (vide si la conversion a réussi).
    pub issues: Vec<String>,
}

fn name_of(o: &Object) -> Option<&[u8]> {
    o.as_name().ok()
}

fn resolve<'a>(doc: &'a Document, o: &'a Object) -> &'a Object {
    match o {
        Object::Reference(id) => doc.get_object(*id).unwrap_or(o),
        _ => o,
    }
}

fn catalog_id(doc: &Document) -> Option<ObjectId> {
    doc.trailer.get(b"Root").and_then(Object::as_reference).ok()
}

/// Chaîne de texte PDF (PDFDocEncoding/latin-1 ou UTF-16BE) → texte.
fn text_of(o: &Object) -> Option<String> {
    let Object::String(b, _) = o else { return None };
    if b.starts_with(&[0xFE, 0xFF]) {
        let units: Vec<u16> = b[2..]
            .as_chunks::<2>()
            .0
            .iter()
            .map(|c| u16::from_be_bytes(*c))
            .collect();
        Some(String::from_utf16_lossy(&units))
    } else if let Some(utf8) = b.strip_prefix(&[0xEF, 0xBB, 0xBF]) {
        // PDF 2.0 : UTF-8 avec marqueur d'ordre.
        Some(String::from_utf8_lossy(utf8).into_owned())
    } else {
        Some(b.iter().map(|c| char::from(*c)).collect())
    }
}

fn text_string(s: &str) -> Object {
    if s.chars().all(|c| (c as u32) < 0x80) {
        Object::String(s.as_bytes().to_vec(), StringFormat::Literal)
    } else {
        let mut b = vec![0xFE, 0xFF];
        for u in s.encode_utf16() {
            b.extend_from_slice(&u.to_be_bytes());
        }
        Object::String(b, StringFormat::Hexadecimal)
    }
}

fn xml_escape(s: &str) -> String {
    s.chars()
        .filter(|c| !c.is_control() || *c == '\t' || *c == '\n')
        .map(|c| match c {
            '&' => "&amp;".to_owned(),
            '<' => "&lt;".to_owned(),
            '>' => "&gt;".to_owned(),
            '"' => "&quot;".to_owned(),
            c => c.to_string(),
        })
        .collect()
}

/// Date PDF (`D:AAAAMMJJHHmmSS±HH'mm'`) → (date PDF normalisée, date XMP).
fn parse_date(s: &str) -> Option<(String, String)> {
    let s = s.trim().trim_start_matches("D:");
    let digits: String = s.chars().take_while(char::is_ascii_digit).collect();
    if digits.len() < 4 {
        return None;
    }
    let part = |a: usize, b: usize, def: &str| digits.get(a..b).unwrap_or(def).to_owned();
    let (y, mo, d, h, mi, se) = (
        part(0, 4, "0000"),
        part(4, 6, "01"),
        part(6, 8, "01"),
        part(8, 10, "00"),
        part(10, 12, "00"),
        part(12, 14, "00"),
    );
    let rest = &s[digits.len()..];
    let (pdf_tz, xmp_tz) = match rest.chars().next() {
        Some(sign @ ('+' | '-')) => {
            let tz: String = rest[1..].chars().filter(char::is_ascii_digit).collect();
            let (th, tm) = (
                tz.get(0..2).unwrap_or("00").to_owned(),
                tz.get(2..4).unwrap_or("00").to_owned(),
            );
            (format!("{sign}{th}'{tm}'"), format!("{sign}{th}:{tm}"))
        }
        _ => ("Z".to_owned(), "Z".to_owned()),
    };
    Some((
        format!("D:{y}{mo}{d}{h}{mi}{se}{pdf_tz}"),
        format!("{y}-{mo}-{d}T{h}:{mi}:{se}{xmp_tz}"),
    ))
}

/// Date courante (UTC).
fn now_dates(t: SystemTime) -> (String, String) {
    let secs = t
        .duration_since(SystemTime::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let days = i64::try_from(secs / 86_400).unwrap_or(0);
    let rem = secs % 86_400;
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    let (h, mi, s) = (rem / 3600, rem % 3600 / 60, rem % 60);
    (
        format!("D:{y:04}{m:02}{d:02}{h:02}{mi:02}{s:02}Z"),
        format!("{y:04}-{m:02}-{d:02}T{h:02}:{mi:02}:{s:02}Z"),
    )
}

/// /Info normalisé et paquet XMP équivalent.
fn metadata(doc: &mut Document, level: Level, now: SystemTime, report: &mut Report) -> Vec<u8> {
    let info_id = doc.trailer.get(b"Info").and_then(Object::as_reference).ok();
    let old: Dictionary = match doc.trailer.get(b"Info") {
        Ok(o) => resolve(doc, o).as_dict().cloned().unwrap_or_default(),
        Err(_) => Dictionary::new(),
    };
    let get = |k: &[u8]| {
        old.get(k)
            .ok()
            .and_then(text_of)
            .filter(|s| !s.trim().is_empty())
    };
    let (title, author, subject, keywords, creator) = (
        get(b"Title"),
        get(b"Author"),
        get(b"Subject"),
        get(b"Keywords"),
        get(b"Creator"),
    );
    let created = get(b"CreationDate").and_then(|d| parse_date(&d));
    let (mod_pdf, mod_xmp) = now_dates(now);
    let producer = "La Boîte PDF".to_owned();
    let standard = [
        &b"Title"[..],
        b"Author",
        b"Subject",
        b"Keywords",
        b"Creator",
        b"Producer",
        b"CreationDate",
        b"ModDate",
        b"Trapped",
    ];
    if old.iter().any(|(k, _)| !standard.contains(&k.as_slice())) {
        report.removed.push("custom_metadata".into());
    }
    let mut info = Dictionary::new();
    for (k, v) in [
        (&b"Title"[..], &title),
        (b"Author", &author),
        (b"Subject", &subject),
    ] {
        if let Some(v) = v {
            info.set(k.to_vec(), text_string(v));
        }
    }
    if let Some(v) = &keywords {
        info.set("Keywords", text_string(v));
    }
    if let Some(v) = &creator {
        info.set("Creator", text_string(v));
    }
    info.set("Producer", text_string(&producer));
    if let Some((pdf, _)) = &created {
        info.set("CreationDate", Object::string_literal(pdf.clone()));
    }
    info.set("ModDate", Object::string_literal(mod_pdf));
    match info_id {
        Some(id) => {
            doc.objects.insert(id, Object::Dictionary(info));
        }
        None => {
            let id = doc.add_object(info);
            doc.trailer.set("Info", id);
        }
    }

    let mut x = String::from("<?xpacket begin=\"\u{feff}\" id=\"W5M0MpCehiHzreSzNTczkc9d\"?>\n<x:xmpmeta xmlns:x=\"adobe:ns:meta/\">\n<rdf:RDF xmlns:rdf=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\">\n");
    x.push_str("<rdf:Description rdf:about=\"\" xmlns:pdfaid=\"http://www.aiim.org/pdfa/ns/id/\" xmlns:dc=\"http://purl.org/dc/elements/1.1/\" xmlns:xmp=\"http://ns.adobe.com/xap/1.0/\" xmlns:pdf=\"http://ns.adobe.com/pdf/1.3/\">\n");
    x.push_str(&format!(
        "<pdfaid:part>{}</pdfaid:part>\n<pdfaid:conformance>B</pdfaid:conformance>\n",
        level.part()
    ));
    x.push_str("<dc:format>application/pdf</dc:format>\n");
    if let Some(t) = &title {
        x.push_str(&format!(
            "<dc:title><rdf:Alt><rdf:li xml:lang=\"x-default\">{}</rdf:li></rdf:Alt></dc:title>\n",
            xml_escape(t)
        ));
    }
    if let Some(a) = &author {
        x.push_str(&format!(
            "<dc:creator><rdf:Seq><rdf:li>{}</rdf:li></rdf:Seq></dc:creator>\n",
            xml_escape(a)
        ));
    }
    if let Some(s) = &subject {
        x.push_str(&format!("<dc:description><rdf:Alt><rdf:li xml:lang=\"x-default\">{}</rdf:li></rdf:Alt></dc:description>\n", xml_escape(s)));
    }
    if let Some(k) = &keywords {
        x.push_str(&format!("<pdf:Keywords>{}</pdf:Keywords>\n", xml_escape(k)));
    }
    x.push_str(&format!(
        "<pdf:Producer>{}</pdf:Producer>\n",
        xml_escape(&producer)
    ));
    if let Some(c) = &creator {
        x.push_str(&format!(
            "<xmp:CreatorTool>{}</xmp:CreatorTool>\n",
            xml_escape(c)
        ));
    }
    if let Some((_, xmp)) = &created {
        x.push_str(&format!("<xmp:CreateDate>{xmp}</xmp:CreateDate>\n"));
    }
    x.push_str(&format!("<xmp:ModifyDate>{mod_xmp}</xmp:ModifyDate>\n<xmp:MetadataDate>{mod_xmp}</xmp:MetadataDate>\n"));
    x.push_str("</rdf:Description>\n</rdf:RDF>\n</x:xmpmeta>\n");
    // Marge de réécriture recommandée par la spécification XMP.
    for _ in 0..20 {
        x.push_str(&" ".repeat(99));
        x.push('\n');
    }
    x.push_str("<?xpacket end=\"w\"?>");
    x.into_bytes()
}

const FORBIDDEN_ACTIONS: [&[u8]; 10] = [
    b"Launch",
    b"Sound",
    b"Movie",
    b"ResetForm",
    b"ImportData",
    b"JavaScript",
    b"Hide",
    b"Rendition",
    b"Trans",
    b"GoTo3DView",
];

fn forbidden_action(doc: &Document, a: &Object, level: Level) -> bool {
    let Ok(d) = resolve(doc, a).as_dict() else {
        return false;
    };
    let s = d.get(b"S").ok().and_then(name_of).unwrap_or_default();
    if FORBIDDEN_ACTIONS.contains(&s) || (level == Level::A1b && s == b"SetOCGState") {
        return true;
    }
    if s == b"Named" {
        let n = d.get(b"N").ok().and_then(name_of).unwrap_or_default();
        return ![&b"NextPage"[..], b"PrevPage", b"FirstPage", b"LastPage"].contains(&n);
    }
    false
}

fn forbidden_annotation(subtype: &[u8], level: Level) -> bool {
    let always: [&[u8]; 5] = [b"Movie", b"Sound", b"Screen", b"3D", b"RichMedia"];
    always.contains(&subtype)
        || (level == Level::A1b && (subtype == b"FileAttachment" || subtype == b"TrapNet"))
}

/// Corrige ce qui peut l'être sans changer l'apparence du document.
fn clean(doc: &mut Document, level: Level, report: &mut Report) {
    let note = |list: &mut Vec<String>, what: &str| {
        if !list.iter().any(|w| w == what) {
            list.push(what.to_owned());
        }
    };
    if let Some(root) = catalog_id(doc) {
        let names = doc
            .get_dictionary(root)
            .ok()
            .and_then(|c| c.get(b"Names").ok().cloned());
        if let Ok(c) = doc.get_dictionary_mut(root) {
            if c.remove(b"AA").is_some() {
                note(&mut report.removed, "document_actions");
            }
        }
        let open = doc
            .get_dictionary(root)
            .ok()
            .and_then(|c| c.get(b"OpenAction").ok().cloned());
        if open.is_some_and(|a| forbidden_action(doc, &a, level)) {
            if let Ok(c) = doc.get_dictionary_mut(root) {
                c.remove(b"OpenAction");
            }
            note(&mut report.removed, "javascript");
        }
        let names_dict = match names {
            Some(Object::Reference(id)) => doc.get_dictionary_mut(id).ok(),
            Some(Object::Dictionary(_)) => doc
                .get_dictionary_mut(root)
                .ok()
                .and_then(|c| c.get_mut(b"Names").ok())
                .and_then(|o| o.as_dict_mut().ok()),
            _ => None,
        };
        if let Some(n) = names_dict {
            if n.remove(b"JavaScript").is_some() {
                note(&mut report.removed, "javascript");
            }
            if level != Level::A3b && n.remove(b"EmbeddedFiles").is_some() {
                note(&mut report.removed, "attachments");
            }
        }
        // Formulaires : pas de XFA, pas de NeedAppearances.
        let form = doc
            .get_dictionary(root)
            .ok()
            .and_then(|c| c.get(b"AcroForm").ok().cloned());
        let form_dict = match form {
            Some(Object::Reference(id)) => doc.get_dictionary_mut(id).ok(),
            Some(Object::Dictionary(_)) => doc
                .get_dictionary_mut(root)
                .ok()
                .and_then(|c| c.get_mut(b"AcroForm").ok())
                .and_then(|o| o.as_dict_mut().ok()),
            _ => None,
        };
        if let Some(f) = form_dict {
            if f.remove(b"XFA").is_some() {
                note(&mut report.removed, "xfa");
            }
            f.remove(b"NeedAppearances");
        }
    }

    let ids: Vec<ObjectId> = doc.objects.keys().copied().collect();
    for id in ids {
        let Some(obj) = doc.objects.get_mut(&id) else {
            continue;
        };
        match obj {
            Object::Stream(s) => {
                let is_image = s.dict.get(b"Subtype").ok().and_then(name_of) == Some(b"Image");
                if is_image {
                    if s.dict
                        .get(b"Interpolate")
                        .and_then(Object::as_bool)
                        .unwrap_or(false)
                    {
                        s.dict.set("Interpolate", false);
                        note(&mut report.fixed, "image_interpolation");
                    }
                    if s.dict.remove(b"Alternates").is_some() | s.dict.remove(b"OPI").is_some() {
                        note(&mut report.removed, "image_alternates");
                    }
                }
                if s.dict.get(b"Subtype").ok().and_then(name_of) == Some(b"Form") {
                    s.dict.remove(b"OPI");
                    s.dict.remove(b"PS");
                }
                // LZW interdit : recompressé en Flate.
                let lzw = |o: &Object| {
                    name_of(o) == Some(b"LZWDecode")
                        || o.as_array()
                            .is_ok_and(|a| a.iter().any(|f| name_of(f) == Some(b"LZWDecode")))
                };
                if s.dict.get(b"Filter").is_ok_and(lzw) && s.decompress().is_ok() {
                    let _ = s.compress();
                    note(&mut report.fixed, "lzw");
                }
            }
            Object::Dictionary(d) => {
                if d.has_type(b"ExtGState") {
                    let tr = d.get(b"TR").is_ok();
                    let tr2 = d
                        .get(b"TR2")
                        .ok()
                        .and_then(name_of)
                        .is_some_and(|n| n != b"Default");
                    if tr || tr2 {
                        d.remove(b"TR");
                        d.remove(b"TR2");
                        note(&mut report.removed, "transfer_functions");
                    }
                }
                if d.get(b"Type").ok().and_then(name_of) == Some(b"Annot")
                    || d.has(b"Subtype") && d.has(b"Rect")
                {
                    let flags = d.get(b"F").and_then(Object::as_i64).unwrap_or(0);
                    let fixed = (flags | 4) & !(1 | 2 | 32);
                    if fixed != flags {
                        d.set("F", fixed);
                        note(&mut report.fixed, "annotation_flags");
                    }
                    if d.remove(b"AA").is_some() {
                        note(&mut report.removed, "annotation_actions");
                    }
                    if level == Level::A1b
                        && d.get(b"CA")
                            .and_then(Object::as_float)
                            .is_ok_and(|v| v < 1.0)
                    {
                        d.set("CA", 1.0);
                        note(&mut report.fixed, "annotation_opacity");
                    }
                }
            }
            _ => {}
        }
    }
    // Actions des liens et annotations interdites (deuxième passage :
    // besoin de lire d'autres objets).
    let annots: Vec<(ObjectId, Vec<u8>, Option<Object>, bool)> = doc
        .objects
        .iter()
        .filter_map(|(id, o)| {
            let d = o.as_dict().ok()?;
            let subtype = d.get(b"Subtype").ok().and_then(name_of)?.to_vec();
            if !d.has(b"Rect") {
                return None;
            }
            let has_ap = d
                .get(b"AP")
                .ok()
                .map(|ap| resolve(doc, ap))
                .and_then(|ap| ap.as_dict().ok())
                .is_some_and(|ap| ap.has(b"N"));
            Some((*id, subtype, d.get(b"A").ok().cloned(), has_ap))
        })
        .collect();
    let mut drop: Vec<ObjectId> = Vec::new();
    for (id, subtype, action, has_ap) in annots {
        if action.is_some_and(|a| forbidden_action(doc, &a, level)) {
            if let Ok(d) = doc.get_dictionary_mut(id) {
                d.remove(b"A");
            }
            note(&mut report.removed, "link_actions");
        }
        let zero_rect = doc
            .get_dictionary(id)
            .ok()
            .and_then(|d| d.get(b"Rect").ok())
            .and_then(|r| r.as_array().ok())
            .is_some_and(|r| {
                let v: Vec<f32> = r.iter().filter_map(|x| x.as_float().ok()).collect();
                v.len() == 4 && (v[2] - v[0]).abs() < 0.01 && (v[3] - v[1]).abs() < 0.01
            });
        let needs_ap = !matches!(subtype.as_slice(), b"Link" | b"Popup") && !zero_rect;
        if forbidden_annotation(&subtype, level) || (needs_ap && !has_ap) {
            drop.push(id);
            note(
                &mut report.removed,
                if has_ap {
                    "forbidden_annotations"
                } else {
                    "annotations_without_appearance"
                },
            );
        } else if level != Level::A1b {
            // PDF/A-2 et 3 : l'apparence ne garde que N.
            if let Some(ap_id) = doc
                .get_dictionary(id)
                .ok()
                .and_then(|d| d.get(b"AP").ok())
                .and_then(|ap| ap.as_reference().ok())
            {
                if let Ok(ap) = doc.get_dictionary_mut(ap_id) {
                    ap.remove(b"D");
                    ap.remove(b"R");
                }
            } else if let Ok(d) = doc.get_dictionary_mut(id) {
                if let Ok(ap) = d.get_mut(b"AP").and_then(Object::as_dict_mut) {
                    ap.remove(b"D");
                    ap.remove(b"R");
                }
            }
        }
    }
    if !drop.is_empty() {
        for (_, page) in doc.get_pages() {
            if let Ok(p) = doc.get_dictionary_mut(page) {
                if let Ok(list) = p.get_mut(b"Annots").and_then(Object::as_array_mut) {
                    list.retain(|a| a.as_reference().map_or(true, |r| !drop.contains(&r)));
                }
            }
        }
        for id in drop {
            doc.objects.remove(&id);
        }
    }
    for (_, page) in doc.get_pages() {
        if let Ok(p) = doc.get_dictionary_mut(page) {
            if p.remove(b"AA").is_some() {
                note(&mut report.removed, "page_actions");
            }
            p.remove(b"PresSteps");
        }
    }
    // PDF/A-3 : chaque pièce jointe déclare sa relation au document.
    if level == Level::A3b {
        let specs: Vec<ObjectId> = doc
            .objects
            .iter()
            .filter(|(_, o)| {
                o.as_dict()
                    .is_ok_and(|d| d.has_type(b"Filespec") || d.has(b"EF"))
            })
            .map(|(id, _)| *id)
            .collect();
        let mut af = Vec::new();
        for id in specs {
            if let Ok(d) = doc.get_dictionary_mut(id) {
                if !d.has(b"AFRelationship") {
                    d.set("AFRelationship", "Unspecified");
                }
                af.push(Object::Reference(id));
            }
        }
        if !af.is_empty() {
            if let Some(root) = catalog_id(doc) {
                if let Ok(c) = doc.get_dictionary_mut(root) {
                    c.set("AF", af);
                }
            }
            for o in doc.objects.values_mut() {
                if let Object::Stream(s) = o {
                    if s.dict.has_type(b"EmbeddedFile") && !s.dict.has(b"Subtype") {
                        s.dict.set(
                            "Subtype",
                            Object::Name(b"application#2Foctet-stream".to_vec()),
                        );
                    }
                }
            }
        }
    }
}

/// Opérateurs de couleur CMJN et espaces DeviceCMYK dans le document.
fn uses_cmyk(doc: &Document) -> bool {
    let named = doc.objects.values().any(|o| match o {
        Object::Stream(s) => s
            .dict
            .get(b"ColorSpace")
            .ok()
            .map(|c| resolve(doc, c))
            .is_some_and(|c| name_of(c) == Some(b"DeviceCMYK")),
        Object::Array(a) => a.iter().any(|x| name_of(x) == Some(b"DeviceCMYK")),
        Object::Dictionary(d) => d
            .get(b"ColorSpace")
            .ok()
            .map(|c| resolve(doc, c))
            .and_then(|c| c.as_dict().ok())
            .is_some_and(|cs| {
                cs.iter()
                    .any(|(_, v)| name_of(resolve(doc, v)) == Some(b"DeviceCMYK"))
            }),
        _ => false,
    });
    if named {
        return true;
    }
    let mut contents: Vec<Vec<u8>> = doc
        .get_pages()
        .values()
        .map(|p| doc.get_page_content(*p))
        .collect();
    for o in doc.objects.values() {
        if let Object::Stream(s) = o {
            if s.dict.get(b"Subtype").ok().and_then(name_of) == Some(b"Form") {
                contents.push(
                    s.decompressed_content()
                        .unwrap_or_else(|_| s.content.clone()),
                );
            }
        }
    }
    contents.iter().any(|c| {
        Content::decode(c).is_ok_and(|c| {
            c.operations.iter().any(|op| {
                matches!(op.operator.as_str(), "k" | "K")
                    || (matches!(op.operator.as_str(), "cs" | "CS")
                        && op.operands.first().and_then(name_of) == Some(b"DeviceCMYK"))
            })
        })
    })
}

fn uses_transparency(doc: &Document) -> bool {
    doc.objects.values().any(|o| {
        let d = match o {
            Object::Stream(s) => &s.dict,
            Object::Dictionary(d) => d,
            _ => return false,
        };
        let smask = d.get(b"SMask").is_ok_and(|v| name_of(v) != Some(b"None"));
        let alpha = [&b"CA"[..], b"ca"]
            .iter()
            .any(|k| d.get(k).and_then(Object::as_float).is_ok_and(|v| v < 1.0))
            && d.has_type(b"ExtGState");
        let blend = d
            .get(b"BM")
            .ok()
            .and_then(name_of)
            .is_some_and(|b| b != b"Normal" && b != b"Compatible");
        let group = d
            .get(b"Group")
            .ok()
            .map(|g| resolve(doc, g))
            .and_then(|g| g.as_dict().ok())
            .is_some_and(|g| g.get(b"S").ok().and_then(name_of) == Some(b"Transparency"));
        smask || alpha || blend || group
    })
}

/// Chaque page porte ses ressources (l'héritage depuis /Pages n'est pas
/// admis par les validateurs PDF/A).
fn explicit_resources(doc: &mut Document) {
    for (_, page) in doc.get_pages() {
        let Ok(d) = doc.get_dictionary(page) else {
            continue;
        };
        if d.has(b"Resources") {
            continue;
        }
        let mut parent = d.get(b"Parent").and_then(Object::as_reference).ok();
        let mut found = None;
        let mut guard = 0;
        while let Some(p) = parent {
            guard += 1;
            let Ok(pd) = doc.get_dictionary(p) else { break };
            if let Ok(r) = pd.get(b"Resources") {
                found = Some(r.clone());
                break;
            }
            parent = pd.get(b"Parent").and_then(Object::as_reference).ok();
            if guard > 64 {
                break;
            }
        }
        if let Ok(d) = doc.get_dictionary_mut(page) {
            d.set(
                "Resources",
                found.unwrap_or_else(|| Object::Dictionary(Dictionary::new())),
            );
        }
    }
}

/// Contrôle des règles que la conversion traite.
pub fn check(doc: &Document, level: Level) -> Vec<String> {
    let mut issues = Vec::new();
    let missing = fonts::missing(doc);
    if !missing.is_empty() {
        issues.push(format!("polices non incorporées : {}", missing.join(", ")));
    }
    let catalog = catalog_id(doc).and_then(|r| doc.get_dictionary(r).ok());
    if level == Level::A1b {
        if uses_transparency(doc) {
            issues.push("transparence (interdite en PDF/A-1 : choisissez le niveau 2b)".into());
        }
        if catalog.is_some_and(|c| c.has(b"OCProperties")) {
            issues.push(
                "contenu optionnel / calques (interdit en PDF/A-1 : choisissez le niveau 2b)"
                    .into(),
            );
        }
        let jpx = doc.objects.values().any(|o| matches!(o, Object::Stream(s) if s.dict.get(b"Filter").is_ok_and(|f| name_of(f) == Some(b"JPXDecode") || f.as_array().is_ok_and(|a| a.iter().any(|x| name_of(x) == Some(b"JPXDecode"))))));
        if jpx {
            issues
                .push("images JPEG 2000 (interdites en PDF/A-1 : choisissez le niveau 2b)".into());
        }
    }
    if uses_cmyk(doc) {
        issues.push("couleurs CMJN non gérées (profil de sortie sRGB)".into());
    }
    let has_js = doc.objects.values().any(|o| {
        o.as_dict()
            .is_ok_and(|d| d.get(b"S").ok().and_then(name_of) == Some(b"JavaScript"))
    });
    if has_js {
        issues.push("actions JavaScript restantes".into());
    }
    if !catalog.is_some_and(|c| c.has(b"Metadata") && c.has(b"OutputIntents")) {
        issues.push("métadonnées XMP ou profil de sortie absents".into());
    }
    if doc.trailer.get(b"ID").is_err() {
        issues.push("identifiant de fichier absent".into());
    }
    issues
}

/// Convertit le document (en mémoire) au niveau demandé.
pub fn convert(doc: &mut Document, level: Level, now: SystemTime) -> Report {
    let mut report = Report {
        level: format!("{}b", level.part()),
        ..Default::default()
    };
    doc.version = if level == Level::A1b {
        "1.4".into()
    } else {
        "1.7".into()
    };
    // Table xref classique : les flux xref (PDF 1.5) sont interdits en PDF/A-1.
    doc.reference_table.cross_reference_type = lopdf::xref::XrefType::CrossReferenceTable;
    clean(doc, level, &mut report);
    let embedded = fonts::embed_missing(doc, level == Level::A1b);
    explicit_resources(doc);
    report.fonts_embedded = embedded.substituted;

    // Profil de sortie sRGB.
    let mut icc = Stream::new(dictionary! { "N" => 3 }, icc::srgb());
    let _ = icc.compress();
    let icc = doc.add_object(icc);
    let intent = doc.add_object(dictionary! {
        "Type" => "OutputIntent",
        "S" => "GTS_PDFA1",
        "OutputConditionIdentifier" => Object::string_literal(icc::DESCRIPTION),
        "Info" => Object::string_literal(icc::DESCRIPTION),
        "RegistryName" => Object::string_literal("http://www.color.org"),
        "DestOutputProfile" => icc,
    });
    // Métadonnées XMP, non compressées (exigé en PDF/A-1).
    let xmp = metadata(doc, level, now, &mut report);
    let meta = doc.add_object(
        Stream::new(
            dictionary! { "Type" => "Metadata", "Subtype" => "XML" },
            xmp,
        )
        .with_compression(false),
    );
    if let Some(root) = catalog_id(doc) {
        if let Ok(c) = doc.get_dictionary_mut(root) {
            c.set("OutputIntents", vec![Object::Reference(intent)]);
            c.set("Metadata", meta);
        }
    }
    // Identifiant du fichier (deux valeurs identiques à la création).
    let id: Vec<u8> = uuid::Uuid::new_v4().as_bytes().to_vec();
    doc.trailer.set(
        "ID",
        vec![
            Object::String(id.clone(), StringFormat::Hexadecimal),
            Object::String(id, StringFormat::Hexadecimal),
        ],
    );
    // Les objets retirés (scripts, pièces jointes…) ne doivent pas rester
    // dans le fichier.
    doc.prune_objects();
    doc.renumber_objects();
    report.issues = check(doc, level);
    for f in embedded.unsupported {
        let msg = format!("police non incorporée sans équivalent libre : {f}");
        if !report.issues.contains(&msg) {
            report.issues.push(msg);
        }
    }
    report
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates_convert_between_pdf_and_xmp() {
        assert_eq!(
            parse_date("D:20240131235959+01'00'"),
            Some((
                "D:20240131235959+01'00'".into(),
                "2024-01-31T23:59:59+01:00".into()
            ))
        );
        assert_eq!(
            parse_date("D:2024").map(|d| d.1),
            Some("2024-01-01T00:00:00Z".into())
        );
        assert_eq!(parse_date("hier"), None);
        assert_eq!(xml_escape("a<b & \"c\""), "a&lt;b &amp; &quot;c&quot;");
    }
}
