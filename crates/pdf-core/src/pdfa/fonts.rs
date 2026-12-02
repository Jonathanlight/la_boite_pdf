//! Incorporation des polices simples non incorporées (Helvetica, Times,
//! Courier, Arial…) par les polices Liberation (SIL OFL 1.1), aux
//! métriques compatibles. La police devient une TrueType non symbolique,
//! encodage WinAnsi (différences conservées), largeurs recalculées depuis
//! la police incorporée : le texte garde sa mise en page.
//!
//! Non pris en charge (signalé) : Symbol, ZapfDingbats et polices à
//! symboles, polices composites (Type0) non incorporées.

use std::collections::BTreeMap;

use lopdf::{dictionary, Dictionary, Document, Object, ObjectId, Stream};

static SANS: [&[u8]; 4] = [
    include_bytes!("../../assets/fonts/LiberationSans-Regular.ttf"),
    include_bytes!("../../assets/fonts/LiberationSans-Bold.ttf"),
    include_bytes!("../../assets/fonts/LiberationSans-Italic.ttf"),
    include_bytes!("../../assets/fonts/LiberationSans-BoldItalic.ttf"),
];
static SERIF: [&[u8]; 4] = [
    include_bytes!("../../assets/fonts/LiberationSerif-Regular.ttf"),
    include_bytes!("../../assets/fonts/LiberationSerif-Bold.ttf"),
    include_bytes!("../../assets/fonts/LiberationSerif-Italic.ttf"),
    include_bytes!("../../assets/fonts/LiberationSerif-BoldItalic.ttf"),
];
static MONO: [&[u8]; 4] = [
    include_bytes!("../../assets/fonts/LiberationMono-Regular.ttf"),
    include_bytes!("../../assets/fonts/LiberationMono-Bold.ttf"),
    include_bytes!("../../assets/fonts/LiberationMono-Italic.ttf"),
    include_bytes!("../../assets/fonts/LiberationMono-BoldItalic.ttf"),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Kind {
    Sans,
    Serif,
    Mono,
}

/// Remplaçant d'une police d'après son nom ; `None` pour les polices à
/// symboles, sans équivalent libre embarqué.
fn substitute(base: &str) -> Option<(Kind, bool, bool)> {
    let name = base
        .split_once('+')
        .map_or(base, |(_, n)| n)
        .to_ascii_lowercase();
    if ["symbol", "dingbat", "wingding", "webding"]
        .iter()
        .any(|s| name.contains(s))
    {
        return None;
    }
    let kind = if name.contains("courier") || name.contains("mono") || name.contains("consol") {
        Kind::Mono
    } else if [
        "times", "serif", "roman", "georgia", "garamond", "cambria", "book",
    ]
    .iter()
    .any(|s| name.contains(s))
        && !name.contains("sans")
    {
        Kind::Serif
    } else {
        Kind::Sans
    };
    let bold = ["bold", "black", "heavy", "semibold", "demi"]
        .iter()
        .any(|s| name.contains(s));
    let italic = name.contains("italic") || name.contains("oblique");
    Some((kind, bold, italic))
}

fn program(kind: Kind, bold: bool, italic: bool) -> &'static [u8] {
    let set = match kind {
        Kind::Sans => &SANS,
        Kind::Serif => &SERIF,
        Kind::Mono => &MONO,
    };
    set[usize::from(bold) + 2 * usize::from(italic)]
}

/// Code WinAnsi (cp1252) → caractère.
fn win_ansi_char(code: u8) -> Option<char> {
    const HIGH: [u16; 32] = [
        0x20AC, 0, 0x201A, 0x0192, 0x201E, 0x2026, 0x2020, 0x2021, 0x02C6, 0x2030, 0x0160, 0x2039,
        0x0152, 0, 0x017D, 0, 0, 0x2018, 0x2019, 0x201C, 0x201D, 0x2022, 0x2013, 0x2014, 0x02DC,
        0x2122, 0x0161, 0x203A, 0x0153, 0, 0x017E, 0x0178,
    ];
    match code {
        0x20..=0x7E | 0xA0..=0xFF => Some(char::from(code)),
        0x80..=0x9F => {
            char::from_u32(u32::from(HIGH[usize::from(code - 0x80)])).filter(|c| *c != '\0')
        }
        _ => None,
    }
}

fn name_of(o: &Object) -> Option<String> {
    o.as_name()
        .ok()
        .map(|n| String::from_utf8_lossy(n).into_owned())
}

/// Différences d'encodage : code → nom de glyphe.
fn differences(doc: &Document, font: &Dictionary) -> (Option<String>, BTreeMap<u8, String>) {
    let mut diffs = BTreeMap::new();
    let enc = font.get(b"Encoding").ok().map(|o| match o {
        Object::Reference(id) => doc.get_object(*id).unwrap_or(o),
        _ => o,
    });
    let base = match enc {
        Some(Object::Name(n)) => Some(String::from_utf8_lossy(n).into_owned()),
        Some(Object::Dictionary(d)) => {
            if let Ok(arr) = d.get(b"Differences").and_then(Object::as_array) {
                let mut code: i64 = 0;
                for item in arr {
                    match item {
                        Object::Integer(i) => code = *i,
                        Object::Name(n) => {
                            if let Ok(c) = u8::try_from(code) {
                                diffs.insert(c, String::from_utf8_lossy(n).into_owned());
                            }
                            code += 1;
                        }
                        _ => {}
                    }
                }
            }
            d.get(b"BaseEncoding").ok().and_then(name_of)
        }
        _ => None,
    };
    (base, diffs)
}

pub struct Embedded {
    /// Noms des polices remplacées.
    pub substituted: Vec<String>,
    /// Polices non incorporées qu'on ne sait pas remplacer.
    pub unsupported: Vec<String>,
}

fn is_embedded(doc: &Document, font: &Dictionary) -> bool {
    let fd = match font.get(b"FontDescriptor") {
        Ok(Object::Reference(id)) => doc.get_dictionary(*id).ok(),
        Ok(Object::Dictionary(d)) => Some(d),
        _ => None,
    };
    fd.is_some_and(|fd| {
        [&b"FontFile"[..], b"FontFile2", b"FontFile3"]
            .iter()
            .any(|k| fd.has(k))
    })
}

/// Incorpore les polices simples qui ne le sont pas.
/// `plain_encoding` (PDF/A-1) : encodage WinAnsi sans tableau de
/// différences, seul admis pour une TrueType non symbolique.
pub fn embed_missing(doc: &mut Document, plain_encoding: bool) -> Embedded {
    let mut out = Embedded {
        substituted: vec![],
        unsupported: vec![],
    };
    let fonts: Vec<ObjectId> = doc
        .objects
        .iter()
        .filter(|(_, o)| o.as_dict().is_ok_and(|d| d.has_type(b"Font")))
        .map(|(id, _)| *id)
        .collect();
    // Un programme de police par variante, partagé par toutes les polices.
    let mut programs: BTreeMap<(Kind, bool, bool), ObjectId> = BTreeMap::new();
    for id in fonts {
        let Ok(font) = doc.get_dictionary(id).cloned() else {
            continue;
        };
        let subtype = font
            .get(b"Subtype")
            .ok()
            .and_then(name_of)
            .unwrap_or_default();
        let base = font
            .get(b"BaseFont")
            .ok()
            .and_then(name_of)
            .unwrap_or_default();
        match subtype.as_str() {
            "Type3" => continue,
            "Type0" => {
                // Les descendantes portent le programme.
                let embedded = font
                    .get(b"DescendantFonts")
                    .and_then(Object::as_array)
                    .ok()
                    .and_then(|a| a.first())
                    .and_then(|o| o.as_reference().ok())
                    .and_then(|r| doc.get_dictionary(r).ok())
                    .is_some_and(|d| is_embedded(doc, d));
                if !embedded {
                    out.unsupported.push(base);
                }
                continue;
            }
            "CIDFontType0" | "CIDFontType2" => continue,
            _ => {}
        }
        if is_embedded(doc, &font) {
            continue;
        }
        let Some(variant) = substitute(&base) else {
            out.unsupported.push(base);
            continue;
        };
        let data = program(variant.0, variant.1, variant.2);
        let Ok(face) = ttf_parser::Face::parse(data, 0) else {
            out.unsupported.push(base);
            continue;
        };
        let file = *programs.entry(variant).or_insert_with(|| {
            let mut s = Stream::new(
                dictionary! { "Length1" => i64::try_from(data.len()).unwrap_or(0) },
                data.to_vec(),
            );
            let _ = s.compress();
            doc.add_object(s)
        });
        let (base_enc, mut diffs) = differences(doc, &font);
        if plain_encoding {
            // Différences identiques à WinAnsi : sans effet, on les retire ;
            // les autres ne sont pas représentables en PDF/A-1.
            diffs.retain(|code, name| {
                win_ansi_char(*code)
                    .and_then(|c| face.glyph_index(c))
                    .and_then(|g| face.glyph_name(g))
                    != Some(name.as_str())
            });
            if !diffs.is_empty() {
                out.unsupported.push(format!(
                    "{base} (encodage personnalisé : choisissez le niveau 2b)"
                ));
                continue;
            }
        }
        // Sans encodage explicite, une police Type1 standard suit
        // StandardEncoding : apostrophes typographiques en 0x27 et 0x60.
        // En PDF/A-1 (WinAnsi strict), ces deux codes donnent ' et `.
        let standard = base_enc.is_none() && subtype == "Type1" && !plain_encoding;
        let upem = f64::from(face.units_per_em());
        let scale = |v: f64| (v * 1000.0 / upem).round() as i64;
        let mut widths = Vec::with_capacity(256);
        let mut new_diffs: Vec<Object> = Vec::new();
        for code in 0u8..=255 {
            let gid = if let Some(name) = diffs.get(&code) {
                face.glyph_index_by_name(name)
            } else if standard && code == 0x27 {
                face.glyph_index('\u{2019}')
            } else if standard && code == 0x60 {
                face.glyph_index('\u{2018}')
            } else {
                win_ansi_char(code).and_then(|c| face.glyph_index(c))
            };
            let adv = gid
                .and_then(|g| face.glyph_hor_advance(g))
                .map_or(0, |a| scale(f64::from(a)));
            widths.push(Object::Integer(adv));
        }
        for (code, name) in &diffs {
            new_diffs.push(Object::Integer(i64::from(*code)));
            new_diffs.push(Object::Name(name.clone().into_bytes()));
        }
        if standard {
            new_diffs.extend([
                Object::Integer(39),
                Object::Name(b"quoteright".to_vec()),
                Object::Integer(96),
                Object::Name(b"quoteleft".to_vec()),
            ]);
        }
        let ps_name = face
            .names()
            .into_iter()
            .find(|n| n.name_id == ttf_parser::name_id::POST_SCRIPT_NAME)
            .and_then(|n| n.to_string())
            .unwrap_or_else(|| "LiberationSans".into());
        let bbox = face.global_bounding_box();
        let mut flags = 32; // non symbolique
        if variant.0 == Kind::Mono {
            flags |= 1;
        }
        if variant.0 == Kind::Serif {
            flags |= 2;
        }
        if variant.2 {
            flags |= 64;
        }
        let descriptor = doc.add_object(dictionary! {
            "Type" => "FontDescriptor",
            "FontName" => Object::Name(ps_name.clone().into_bytes()),
            "Flags" => flags,
            "FontBBox" => vec![scale(f64::from(bbox.x_min)).into(), scale(f64::from(bbox.y_min)).into(), scale(f64::from(bbox.x_max)).into(), scale(f64::from(bbox.y_max)).into()],
            "ItalicAngle" => Object::Real(face.italic_angle()),
            "Ascent" => scale(f64::from(face.ascender())),
            "Descent" => scale(f64::from(face.descender())),
            "CapHeight" => scale(f64::from(face.capital_height().unwrap_or(face.ascender()))),
            "StemV" => if variant.1 { 140 } else { 80 },
            "FontFile2" => file,
        });
        let encoding = if new_diffs.is_empty() {
            Object::Name(b"WinAnsiEncoding".to_vec())
        } else {
            Object::Dictionary(
                dictionary! { "Type" => "Encoding", "BaseEncoding" => "WinAnsiEncoding", "Differences" => new_diffs },
            )
        };
        if let Ok(f) = doc.get_dictionary_mut(id) {
            f.set("Subtype", "TrueType");
            f.set("BaseFont", Object::Name(ps_name.into_bytes()));
            f.set("FirstChar", 0);
            f.set("LastChar", 255);
            f.set("Widths", widths);
            f.set("FontDescriptor", descriptor);
            f.set("Encoding", encoding);
            f.remove(b"ToUnicode");
        }
        out.substituted.push(base);
    }
    out.substituted.sort();
    out.substituted.dedup();
    out.unsupported.sort();
    out.unsupported.dedup();
    out
}

/// Polices non incorporées restantes (contrôle de conformité).
pub fn missing(doc: &Document) -> Vec<String> {
    let mut out = Vec::new();
    for o in doc.objects.values() {
        let Ok(d) = o.as_dict() else { continue };
        if !d.has_type(b"Font") {
            continue;
        }
        let subtype = d.get(b"Subtype").ok().and_then(name_of).unwrap_or_default();
        if matches!(subtype.as_str(), "Type3" | "Type0") {
            continue;
        }
        if !is_embedded(doc, d) {
            out.push(
                d.get(b"BaseFont")
                    .ok()
                    .and_then(name_of)
                    .unwrap_or_else(|| "?".into()),
            );
        }
    }
    out.sort();
    out.dedup();
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn substitutes_by_name() {
        assert_eq!(
            substitute("Helvetica-BoldOblique"),
            Some((Kind::Sans, true, true))
        );
        assert_eq!(
            substitute("ABCDEF+Times-Roman"),
            Some((Kind::Serif, false, false))
        );
        assert_eq!(substitute("Courier"), Some((Kind::Mono, false, false)));
        assert_eq!(substitute("ArialMT"), Some((Kind::Sans, false, false)));
        assert_eq!(substitute("ZapfDingbats"), None);
        assert_eq!(win_ansi_char(0x80), Some('€'));
        assert_eq!(win_ansi_char(0x81), None);
    }

    #[test]
    fn embedded_programs_parse() {
        for set in [&SANS, &SERIF, &MONO] {
            for data in set.iter() {
                assert!(ttf_parser::Face::parse(data, 0).is_ok());
            }
        }
    }
}
