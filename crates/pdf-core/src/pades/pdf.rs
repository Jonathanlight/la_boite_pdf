//! Écriture et vérification des signatures PAdES dans le PDF.
//!
//! Écriture : un champ de signature (`/FT /Sig`) et son dictionnaire `/Sig`
//! sont ajoutés en mise à jour incrémentale, avec un `/Contents` réservé.
//! On calcule ensuite l'empreinte des deux plages qui l'entourent
//! (`/ByteRange`), puis on y insère le CMS signé, sans changer la longueur
//! du fichier.

use std::time::SystemTime;

use lopdf::{
    dictionary, Dictionary, Document, IncrementalDocument, Object, ObjectId, Stream, StringFormat,
};
use serde::{Deserialize, Serialize};
use x509_cert::Certificate;

use super::cms_sig;
use super::identity::{bad, Identity};
use crate::document::{deref_dict, has_digital_signature};
use crate::error::{Error, Result};
use crate::tools::sign::{placement_user_rect, stamp, validate_placement, PageTarget, Placement};

/// Octets réservés pour le CMS (certificats compris).
const RESERVED: usize = 24 * 1024;
const PLACEHOLDER: i64 = 9_999_999_999;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct CertSignOptions {
    pub reason: Option<String>,
    pub location: Option<String>,
    pub contact: Option<String>,
    /// Apparence visible : éléments dessinés sur une page (signature,
    /// nom, date). Vide : signature invisible.
    pub appearance: Vec<Placement>,
}

fn pdf_text(s: &str) -> Object {
    // Chaîne texte PDF en UTF-16BE avec BOM : accents et tous scripts.
    let mut bytes = vec![0xFE, 0xFF];
    for u in s.encode_utf16() {
        bytes.extend_from_slice(&u.to_be_bytes());
    }
    Object::String(bytes, StringFormat::Hexadecimal)
}

/// Date au format PDF (`D:AAAAMMJJHHmmSSZ`), en UTC.
pub fn pdf_date(t: SystemTime) -> String {
    let secs = t
        .duration_since(SystemTime::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let days = i64::try_from(secs / 86_400).unwrap_or(0);
    let rem = secs % 86_400;
    // Conversion jours → date civile (algorithme de Howard Hinnant).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!(
        "D:{y:04}{m:02}{d:02}{:02}{:02}{:02}Z",
        rem / 3600,
        rem % 3600 / 60,
        rem % 60
    )
}

fn find(hay: &[u8], needle: &[u8], from: usize) -> Option<usize> {
    hay.get(from..)?
        .windows(needle.len())
        .position(|w| w == needle)
        .map(|p| p + from)
}

fn common_name(cert: &Certificate) -> String {
    let subject = cert.tbs_certificate.subject.to_string();
    subject
        .split(',')
        .find_map(|part| part.trim().strip_prefix("CN="))
        .map(str::to_owned)
        .unwrap_or(subject)
}

/// Ajoute le champ à l'AcroForm du catalogue (créé au besoin).
fn register_field(doc: &mut Document, widget: ObjectId) -> Result<()> {
    let root = doc
        .trailer
        .get(b"Root")
        .and_then(Object::as_reference)
        .map_err(|e| bad(e.to_string()))?;
    let catalog = doc
        .get_dictionary(root)
        .map_err(|e| bad(e.to_string()))?
        .clone();
    let (mut acroform, acro_ref) = match catalog.get(b"AcroForm") {
        Ok(Object::Reference(id)) => (
            doc.get_dictionary(*id)
                .map_err(|e| bad(e.to_string()))?
                .clone(),
            Some(*id),
        ),
        Ok(Object::Dictionary(d)) => (d.clone(), None),
        _ => (Dictionary::new(), None),
    };
    let mut fields = match acroform.get(b"Fields") {
        Ok(Object::Array(a)) => a.clone(),
        Ok(Object::Reference(id)) => doc
            .get_object(*id)
            .and_then(Object::as_array)
            .cloned()
            .unwrap_or_default(),
        _ => vec![],
    };
    fields.push(Object::Reference(widget));
    acroform.set("Fields", fields);
    acroform.set("SigFlags", 3);
    match acro_ref {
        Some(id) => {
            doc.objects.insert(id, Object::Dictionary(acroform));
        }
        None => {
            doc.get_dictionary_mut(root)
                .map_err(|e| bad(e.to_string()))?
                .set("AcroForm", acroform);
        }
    }
    Ok(())
}

fn add_annotation(doc: &mut Document, page: ObjectId, widget: ObjectId) -> Result<()> {
    let annots = doc
        .get_dictionary(page)
        .ok()
        .and_then(|p| p.get(b"Annots").ok().cloned());
    match annots {
        Some(Object::Reference(id)) => {
            let mut arr = doc
                .get_object(id)
                .and_then(Object::as_array)
                .cloned()
                .unwrap_or_default();
            arr.push(Object::Reference(widget));
            doc.objects.insert(id, Object::Array(arr));
        }
        other => {
            let mut arr = match other {
                Some(Object::Array(a)) => a,
                _ => vec![],
            };
            arr.push(Object::Reference(widget));
            doc.get_dictionary_mut(page)
                .map_err(|e| bad(e.to_string()))?
                .set("Annots", arr);
        }
    }
    Ok(())
}

/// Signe `bytes` (PDF non chiffré) et renvoie le nouveau fichier.
pub fn sign_pdf(
    bytes: &[u8],
    identity: &Identity,
    opts: &CertSignOptions,
    now: SystemTime,
) -> Result<Vec<u8>> {
    opts.appearance.iter().try_for_each(validate_placement)?;
    let prev = Document::load_mem(bytes).map_err(|e| Error::MalformedPdf {
        path: "document".into(),
        detail: e.to_string(),
    })?;
    if prev.trailer.get(b"Encrypt").is_ok() {
        return Err(Error::InvalidOptions(
            "la signature par certificat d'un PDF protégé par mot de passe n'est pas encore prise en charge : déverrouillez-le d'abord".into(),
        ));
    }
    let pages = prev.get_pages();
    let count = u32::try_from(pages.len()).unwrap_or(u32::MAX);
    let mut full = prev.clone();

    // Apparence visible : dessinée dans le contenu de la page, couverte par
    // la signature ; le widget en délimite la zone.
    let page_no = match opts.appearance.first().map(|p| &p.pages) {
        Some(PageTarget::Page { page }) => *page,
        Some(PageTarget::First) | None => 1,
        Some(PageTarget::Last) => count,
        Some(PageTarget::All { .. }) => {
            return Err(Error::InvalidOptions(
                "l'apparence se pose sur une seule page".into(),
            ))
        }
    };
    let page_id = *pages.get(&page_no).ok_or(Error::PageOutOfRange {
        page: page_no,
        count,
    })?;
    let mut rect = [0.0f64; 4];
    if !opts.appearance.is_empty() {
        if opts
            .appearance
            .iter()
            .any(|p| p.pages != PageTarget::Page { page: page_no })
        {
            return Err(Error::InvalidOptions(
                "tous les éléments de l'apparence doivent être sur la même page".into(),
            ));
        }
        let rects: Vec<[f64; 4]> = opts
            .appearance
            .iter()
            .map(|p| placement_user_rect(&prev, page_id, p))
            .collect();
        rect = [
            rects.iter().map(|r| r[0]).fold(f64::MAX, f64::min),
            rects.iter().map(|r| r[1]).fold(f64::MAX, f64::min),
            rects.iter().map(|r| r[2]).fold(f64::MIN, f64::max),
            rects.iter().map(|r| r[3]).fold(f64::MIN, f64::max),
        ];
        stamp(&mut full, &opts.appearance)?;
    }

    let mut sig = dictionary! {
        "Type" => "Sig",
        "Filter" => "Adobe.PPKLite",
        "SubFilter" => "ETSI.CAdES.detached",
        "ByteRange" => vec![0.into(), PLACEHOLDER.into(), PLACEHOLDER.into(), PLACEHOLDER.into()],
        "Contents" => Object::String(vec![0u8; RESERVED], StringFormat::Hexadecimal),
        "M" => Object::string_literal(pdf_date(now)),
        "Name" => pdf_text(&common_name(&identity.cert)),
        "Prop_Build" => dictionary! { "App" => dictionary! { "Name" => "LaBoitePDF" } },
    };
    for (key, value) in [
        ("Reason", &opts.reason),
        ("Location", &opts.location),
        ("ContactInfo", &opts.contact),
    ] {
        if let Some(v) = value.as_deref().filter(|v| !v.trim().is_empty()) {
            sig.set(key, pdf_text(v));
        }
    }
    let sig_id = full.add_object(sig);

    let w = (rect[2] - rect[0]).max(0.0);
    let h = (rect[3] - rect[1]).max(0.0);
    let bbox: Vec<Object> = [0.0, 0.0, w, h]
        .iter()
        .map(|v| Object::Real(*v as f32))
        .collect();
    let ap = full.add_object(Stream::new(
        dictionary! { "Type" => "XObject", "Subtype" => "Form", "BBox" => bbox },
        Vec::new(),
    ));
    let existing = full
        .objects
        .values()
        .filter(|o| {
            o.as_dict().is_ok_and(|d| {
                d.get(b"FT")
                    .and_then(Object::as_name)
                    .is_ok_and(|n| n == b"Sig")
            })
        })
        .count();
    let rect_obj: Vec<Object> = rect.iter().map(|v| Object::Real(*v as f32)).collect();
    let widget = full.add_object(dictionary! {
        "Type" => "Annot",
        "Subtype" => "Widget",
        "FT" => "Sig",
        "T" => pdf_text(&format!("Signature{}", existing + 1)),
        "V" => sig_id,
        "F" => 132,
        "P" => page_id,
        "Rect" => rect_obj,
        "AP" => dictionary! { "N" => ap },
    });
    add_annotation(&mut full, page_id, widget)?;
    register_field(&mut full, widget)?;

    // Mise à jour incrémentale : seuls les objets nouveaux ou modifiés.
    let mut inc = IncrementalDocument::create_from(bytes.to_vec(), prev);
    let prev_objects = inc.get_prev_documents().objects.clone();
    for (id, obj) in &full.objects {
        if prev_objects.get(id) != Some(obj) {
            inc.new_document.objects.insert(*id, obj.clone());
        }
    }
    inc.new_document.max_id = full.max_id;
    let mut out = Vec::with_capacity(bytes.len() + RESERVED * 2 + 4096);
    inc.save_to(&mut out)
        .map_err(|e| Error::Internal(e.to_string()))?;

    // Emplacements réservés, dans la partie ajoutée uniquement.
    let placeholder = format!("{PLACEHOLDER} {PLACEHOLDER} {PLACEHOLDER}");
    let br = find(&out, placeholder.as_bytes(), bytes.len())
        .ok_or_else(|| Error::Internal("ByteRange introuvable".into()))?;
    let mut hex_needle = vec![b'<'];
    hex_needle.extend(std::iter::repeat_n(b'0', RESERVED * 2));
    hex_needle.push(b'>');
    let start = find(&out, &hex_needle, bytes.len())
        .ok_or_else(|| Error::Internal("Contents introuvable".into()))?;
    let end = start + hex_needle.len();
    let len = out.len();

    let ranges = format!("{} {} {}", start, end, len - end);
    if ranges.len() > placeholder.len() {
        return Err(Error::Internal(
            "document trop volumineux pour la plage réservée".into(),
        ));
    }
    out[br..br + placeholder.len()]
        .copy_from_slice(format!("{ranges:<width$}", width = placeholder.len()).as_bytes());

    let digest = cms_sig::hash(
        cms_sig::digest_for(&identity.key),
        &[&out[..start], &out[end..]],
    )?;
    let cms = cms_sig::sign_digest(identity, &digest)?;
    if cms.len() > RESERVED {
        return Err(Error::Internal(
            "signature plus grande que l'espace réservé".into(),
        ));
    }
    let hex: String = cms.iter().map(|b| format!("{b:02X}")).collect();
    out[start + 1..start + 1 + hex.len()].copy_from_slice(hex.as_bytes());
    Ok(out)
}

#[derive(Debug, Clone, Serialize)]
pub struct CertificateInfo {
    pub subject: String,
    pub common_name: String,
    pub issuer: String,
    pub serial: String,
    pub not_before: String,
    pub not_after: String,
    pub self_signed: bool,
    /// Certificat de test produit par La Boîte PDF (sans valeur).
    pub test_certificate: bool,
}

pub fn certificate_info(cert: &Certificate) -> CertificateInfo {
    let tbs = &cert.tbs_certificate;
    let subject = tbs.subject.to_string();
    CertificateInfo {
        common_name: common_name(cert),
        issuer: tbs.issuer.to_string(),
        serial: tbs
            .serial_number
            .as_bytes()
            .iter()
            .map(|b| format!("{b:02X}"))
            .collect(),
        not_before: tbs.validity.not_before.to_string(),
        not_after: tbs.validity.not_after.to_string(),
        self_signed: tbs.subject == tbs.issuer,
        test_certificate: subject.contains("certificat de TEST")
            || subject.contains("certificat de test"),
        subject,
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct SignatureReport {
    pub field: String,
    pub signer: Option<CertificateInfo>,
    /// Date déclarée par le signataire (`/M`), non certifiée en B-B.
    pub signing_time: Option<String>,
    pub reason: Option<String>,
    pub location: Option<String>,
    pub sub_filter: Option<String>,
    /// L'empreinte et la signature cryptographique sont correctes.
    pub intact: bool,
    /// La signature couvre tout le fichier tel qu'il est aujourd'hui.
    pub covers_whole_file: bool,
    /// Le certificat était dans sa période de validité à la date déclarée.
    pub certificate_in_validity: Option<bool>,
    pub algorithm: Option<String>,
    pub error: Option<String>,
}

fn text_of(obj: Option<&Object>) -> Option<String> {
    match obj? {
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

fn signature_fields(doc: &Document) -> Vec<(String, Dictionary)> {
    let Some(acro) = doc
        .catalog()
        .ok()
        .and_then(|c| deref_dict(doc, c.get(b"AcroForm").ok()))
    else {
        return vec![];
    };
    let Ok(fields) = acro.get(b"Fields").and_then(Object::as_array) else {
        return vec![];
    };
    let mut stack: Vec<ObjectId> = fields
        .iter()
        .filter_map(|o| o.as_reference().ok())
        .collect();
    let mut seen = std::collections::HashSet::new();
    let mut out = Vec::new();
    while let Some(id) = stack.pop() {
        if !seen.insert(id) {
            continue;
        }
        let Ok(f) = doc.get_dictionary(id) else {
            continue;
        };
        if f.get(b"FT")
            .and_then(Object::as_name)
            .is_ok_and(|n| n == b"Sig")
        {
            if let Some(v) = deref_dict(doc, f.get(b"V").ok()) {
                out.push((text_of(f.get(b"T").ok()).unwrap_or_default(), v.clone()));
            }
        }
        if let Ok(kids) = f.get(b"Kids").and_then(Object::as_array) {
            stack.extend(kids.iter().filter_map(|o| o.as_reference().ok()));
        }
    }
    out.reverse();
    out
}

fn check_one(bytes: &[u8], field: String, v: &Dictionary) -> SignatureReport {
    let mut report = SignatureReport {
        field,
        signer: None,
        signing_time: text_of(v.get(b"M").ok()),
        reason: text_of(v.get(b"Reason").ok()),
        location: text_of(v.get(b"Location").ok()),
        sub_filter: text_of(v.get(b"SubFilter").ok()),
        intact: false,
        covers_whole_file: false,
        certificate_in_validity: None,
        algorithm: None,
        error: None,
    };
    let range: Vec<i64> = v
        .get(b"ByteRange")
        .and_then(Object::as_array)
        .map(|a| a.iter().filter_map(|o| o.as_i64().ok()).collect())
        .unwrap_or_default();
    let contents = match v.get(b"Contents") {
        Ok(Object::String(b, _)) => b.clone(),
        _ => {
            report.error = Some("contenu de signature absent".into());
            return report;
        }
    };
    let [a, b, c, d] = range[..] else {
        report.error = Some("plage d'octets invalide".into());
        return report;
    };
    let len = bytes.len() as i64;
    if a != 0 || b < 0 || c < b || d < 0 || c + d > len {
        report.error = Some("plage d'octets invalide".into());
        return report;
    }
    let (b, c, d) = (b as usize, c as usize, d as usize);
    report.covers_whole_file = c + d == bytes.len();
    match cms_sig::verify(&contents, &[&bytes[..b], &bytes[c..c + d]]) {
        Ok(check) => {
            report.intact = check.digest_matches && check.signature_valid;
            report.algorithm = Some(check.digest_algorithm.to_string());
            if let Some(m) = &report.signing_time {
                report.certificate_in_validity = validity_at(&check.signer, m);
            }
            report.signer = Some(certificate_info(&check.signer));
        }
        Err(e) => report.error = Some(e.to_string()),
    }
    report
}

/// `D:AAAAMMJJHHmmSS…` → AAAAMMJJHHmmSS, pour comparer aux dates du
/// certificat.
fn compact_pdf_date(m: &str) -> Option<String> {
    let digits: String = m
        .trim_start_matches("D:")
        .chars()
        .take_while(char::is_ascii_digit)
        .collect();
    (digits.len() >= 8).then(|| format!("{digits:0<14}"))
}

fn validity_at(cert: &Certificate, m: &str) -> Option<bool> {
    let when = compact_pdf_date(m)?;
    let fmt = |t: &x509_cert::time::Time| {
        let dt = t.to_date_time();
        format!(
            "{:04}{:02}{:02}{:02}{:02}{:02}",
            dt.year(),
            dt.month(),
            dt.day(),
            dt.hour(),
            dt.minutes(),
            dt.seconds()
        )
    };
    let v = &cert.tbs_certificate.validity;
    Some(fmt(&v.not_before) <= when && when <= fmt(&v.not_after))
}

/// Liste et vérifie toutes les signatures numériques du document.
pub fn verify_pdf(bytes: &[u8]) -> Result<Vec<SignatureReport>> {
    let doc = Document::load_mem(bytes).map_err(|e| Error::MalformedPdf {
        path: "document".into(),
        detail: e.to_string(),
    })?;
    if !has_digital_signature(&doc) {
        return Ok(vec![]);
    }
    Ok(signature_fields(&doc)
        .into_iter()
        .map(|(field, v)| check_one(bytes, field, &v))
        .collect())
}

/// Encode un certificat en PEM (pour l'export et la confiance).
pub fn certificate_pem(cert: &Certificate) -> Result<String> {
    use der::EncodePem;
    cert.to_pem(der::pem::LineEnding::LF)
        .map_err(|e| bad(e.to_string()))
}
