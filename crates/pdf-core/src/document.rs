use std::fs;
use std::io::BufWriter;
use std::path::{Path, PathBuf};

use lopdf::{Dictionary, Document, Object, ObjectId};
use serde::Serialize;

use crate::error::{Error, Result};
use crate::tool::InputFile;

/// Document ouvert, déchiffré si besoin.
pub struct PdfDoc {
    pub doc: Document,
    pub path: PathBuf,
    /// Le fichier d'origine était chiffré. Les outils qui réécrivent le
    /// document doivent le signaler à l'utilisateur, car la sortie ne l'est
    /// plus tant que le rechiffrement (J4, via qpdf) n'est pas en place.
    pub was_encrypted: bool,
}

/// Ouvre un PDF. Erreurs possibles : `PasswordRequired`, `WrongPassword`,
/// `MalformedPdf`, `Io`. Ne panique jamais sur un fichier malformé.
pub fn open(input: &InputFile) -> Result<PdfDoc> {
    let path = &input.path;
    let doc = match &input.password {
        Some(pw) => Document::load_with_password(path, pw.expose()),
        None => Document::load(path),
    }
    .map_err(|e| Error::from_lopdf(path, e))?;

    let was_encrypted = doc.trailer.get(b"Encrypt").is_ok() || doc.encryption_state.is_some();
    // Sans mot de passe valide, lopdf rend un document encore chiffré dont
    // les flux sont illisibles.
    if doc.is_encrypted() && doc.encryption_state.is_none() {
        return Err(Error::PasswordRequired { path: path.clone() });
    }
    if doc.get_pages().is_empty() {
        return Err(Error::MalformedPdf {
            path: path.clone(),
            detail: "aucune page trouvée".into(),
        });
    }

    Ok(PdfDoc {
        doc,
        path: path.clone(),
        was_encrypted,
    })
}

/// Enregistre le document sans chiffrement dans `dest`, qui doit se trouver
/// dans le dossier de travail.
pub fn save(doc: &mut Document, dest: &Path) -> Result<()> {
    // Le document est déjà déchiffré en mémoire : on retire le
    // dictionnaire /Encrypt pour ne pas produire un fichier incohérent.
    doc.trailer.remove(b"Encrypt");
    doc.encryption_state = None;
    let file = fs::File::create(dest).map_err(|e| Error::io(dest, e))?;
    let mut w = BufWriter::new(file);
    doc.save_to(&mut w).map_err(|e| Error::io(dest, e))?;
    Ok(())
}

#[derive(Debug, Clone, Serialize)]
pub struct PdfInfo {
    pub page_count: u32,
    pub version: String,
    pub encrypted: bool,
    /// Le document contient au moins une signature numérique.
    pub has_digital_signature: bool,
    pub has_acroform: bool,
}

pub fn inspect(input: &InputFile) -> Result<PdfInfo> {
    let pdf = open(input)?;
    let doc = &pdf.doc;
    let acroform = catalog(doc).and_then(|c| deref_dict(doc, c.get(b"AcroForm").ok()));
    Ok(PdfInfo {
        page_count: u32::try_from(doc.get_pages().len()).unwrap_or(u32::MAX),
        version: doc.version.clone(),
        encrypted: pdf.was_encrypted,
        has_digital_signature: has_digital_signature(doc),
        has_acroform: acroform.is_some(),
    })
}

/// Le document contient au moins un champ de signature numérique rempli.
pub fn has_digital_signature(doc: &Document) -> bool {
    catalog(doc)
        .and_then(|c| deref_dict(doc, c.get(b"AcroForm").ok()))
        .is_some_and(|af| has_signature_field(doc, af))
}

fn catalog(doc: &Document) -> Option<&Dictionary> {
    doc.catalog().ok()
}

pub(crate) fn deref_dict<'a>(doc: &'a Document, obj: Option<&'a Object>) -> Option<&'a Dictionary> {
    match obj? {
        Object::Dictionary(d) => Some(d),
        Object::Reference(id) => doc.get_dictionary(*id).ok(),
        _ => None,
    }
}

fn has_signature_field(doc: &Document, acroform: &Dictionary) -> bool {
    let Ok(fields) = acroform.get(b"Fields").and_then(Object::as_array) else {
        return false;
    };
    let mut stack: Vec<ObjectId> = fields
        .iter()
        .filter_map(|o| o.as_reference().ok())
        .collect();
    let mut seen = std::collections::HashSet::new();
    while let Some(id) = stack.pop() {
        if !seen.insert(id) {
            continue;
        }
        let Ok(field) = doc.get_dictionary(id) else {
            continue;
        };
        let is_sig = field
            .get(b"FT")
            .and_then(Object::as_name)
            .is_ok_and(|n| n == b"Sig");
        if is_sig && field.get(b"V").is_ok() {
            return true;
        }
        if let Ok(kids) = field.get(b"Kids").and_then(Object::as_array) {
            stack.extend(kids.iter().filter_map(|o| o.as_reference().ok()));
        }
    }
    false
}

/// Attribut de page éventuellement hérité de l'arbre des pages
/// (`/Rotate`, `/MediaBox`, `/CropBox`, `/Resources`).
pub fn inherited_attr<'a>(doc: &'a Document, page: ObjectId, key: &[u8]) -> Option<&'a Object> {
    let mut current = doc.get_dictionary(page).ok()?;
    // Borne anti-cycle : un arbre des pages malveillant peut boucler.
    for _ in 0..64 {
        if let Ok(v) = current.get(key) {
            return Some(v);
        }
        let parent = current.get(b"Parent").and_then(Object::as_reference).ok()?;
        current = doc.get_dictionary(parent).ok()?;
    }
    None
}

/// Rotation affichée de la page, normalisée en 0, 90, 180 ou 270.
pub fn page_rotation(doc: &Document, page: ObjectId) -> i64 {
    let raw = inherited_attr(doc, page, b"Rotate")
        .and_then(|o| o.as_i64().ok())
        .unwrap_or(0);
    raw.rem_euclid(360) / 90 * 90
}

/// Largeur et hauteur visibles de la page, rotation comprise, en points.
pub fn page_display_size(doc: &Document, page: ObjectId) -> Option<(f32, f32)> {
    let boxed =
        inherited_attr(doc, page, b"CropBox").or_else(|| inherited_attr(doc, page, b"MediaBox"))?;
    let arr = match boxed {
        Object::Array(a) => a,
        Object::Reference(id) => doc.get_object(*id).ok()?.as_array().ok()?,
        _ => return None,
    };
    let n: Vec<f32> = arr.iter().filter_map(|o| o.as_float().ok()).collect();
    if n.len() != 4 {
        return None;
    }
    let (w, h) = ((n[2] - n[0]).abs(), (n[3] - n[1]).abs());
    if page_rotation(doc, page) % 180 == 0 {
        Some((w, h))
    } else {
        Some((h, w))
    }
}
