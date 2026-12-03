//! Signature visuelle : chaque élément (signature, paraphe, date, texte,
//! case) devient un Form XObject vectoriel, dessiné dans le flux de contenu
//! de la page. Ce n'est pas une annotation : il ne peut pas être retiré
//! comme un commentaire, et le reste de la page est rendu à l'identique.
//!
//! Si le document porte une signature numérique, l'ajout peut se faire en
//! mise à jour incrémentale : les octets d'origine sont conservés tels quels
//! et les modifications sont ajoutées à la suite.

use std::collections::BTreeSet;
use std::fs;
use std::io::BufWriter;

use lopdf::{dictionary, Dictionary, Document, IncrementalDocument, Object, ObjectId, Stream};
use serde::{Deserialize, Serialize};

use crate::document::{self, has_digital_signature, inherited_attr};
use crate::error::{Error, Result};
use crate::geometry::{page_geometry, Matrix};
use crate::svg::{self, fmt_num};
use crate::tool::{Category, InputFile, InputMode, Produced, RunContext, Tool, ToolMeta};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum PageTarget {
    /// Une page (numérotée à partir de 1).
    Page { page: u32 },
    /// Toutes les pages, sauf celles listées.
    All {
        #[serde(default)]
        exclude: Vec<u32>,
    },
    /// Première page (flux de travail sur des documents variés).
    First,
    /// Dernière page, quel que soit le nombre de pages.
    Last,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Content {
    /// Dessin vectoriel (signature, paraphe, tampon, case à cocher…).
    /// `keep_colors` : chaque tracé garde ses couleurs (formes de l'éditeur).
    Svg {
        svg: String,
        color: String,
        #[serde(default)]
        keep_colors: bool,
    },
    /// Texte réel, sélectionnable (date, nom, texte libre), en Helvetica.
    Text { text: String, color: String },
    /// Bloc de texte de l'éditeur : plusieurs lignes, police, gras,
    /// italique, alignement. Coupé à la largeur du bloc.
    TextBox {
        text: String,
        #[serde(default)]
        family: Family,
        #[serde(default)]
        bold: bool,
        #[serde(default)]
        italic: bool,
        size: f64,
        color: String,
        #[serde(default)]
        align: Align,
    },
    /// Image (PNG, JPEG) ; le chemin est vérifié par l'app.
    Image { path: std::path::PathBuf },
    /// Signature de la bibliothèque, par identifiant (flux de travail
    /// enregistrés : aucun SVG en clair sur le disque). L'app la remplace
    /// par son SVG au lancement, bibliothèque déverrouillée.
    Vault { item: String, color: String },
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Family {
    #[default]
    Helvetica,
    Times,
    Courier,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Align {
    #[default]
    Left,
    Center,
    Right,
}

fn base_font(f: Family, bold: bool, italic: bool) -> &'static str {
    match (f, bold, italic) {
        (Family::Helvetica, false, false) => "Helvetica",
        (Family::Helvetica, true, false) => "Helvetica-Bold",
        (Family::Helvetica, false, true) => "Helvetica-Oblique",
        (Family::Helvetica, true, true) => "Helvetica-BoldOblique",
        (Family::Times, false, false) => "Times-Roman",
        (Family::Times, true, false) => "Times-Bold",
        (Family::Times, false, true) => "Times-Italic",
        (Family::Times, true, true) => "Times-BoldItalic",
        (Family::Courier, false, false) => "Courier",
        (Family::Courier, true, false) => "Courier-Bold",
        (Family::Courier, false, true) => "Courier-Oblique",
        (Family::Courier, true, true) => "Courier-BoldOblique",
    }
}

/// Largeur d'un texte WinAnsi (l'italique a les métriques du romain).
pub(crate) fn text_width(f: Family, bold: bool, bytes: &[u8], size: f64) -> f64 {
    let table = match (f, bold) {
        (Family::Helvetica, false) => Some(&crate::metrics::HELVETICA),
        (Family::Helvetica, true) => Some(&crate::metrics::HELVETICA_BOLD),
        (Family::Times, false) => Some(&crate::metrics::TIMES_ROMAN),
        (Family::Times, true) => Some(&crate::metrics::TIMES_BOLD),
        (Family::Courier, _) => None,
    };
    bytes
        .iter()
        .map(|b| table.map_or(600.0, |t| f64::from(t[usize::from(*b)])))
        .sum::<f64>()
        * size
        / 1000.0
}

/// Coupe un texte en lignes qui tiennent dans `width`.
pub(crate) fn wrap_lines(text: &str, f: Family, bold: bool, size: f64, width: f64) -> Vec<Vec<u8>> {
    let mut lines = Vec::new();
    for para in text.split('\n') {
        let mut line: Vec<u8> = Vec::new();
        for word in para.split(' ') {
            let w = win_ansi(word);
            let mut candidate = line.clone();
            if !candidate.is_empty() {
                candidate.push(b' ');
            }
            candidate.extend_from_slice(&w);
            if !line.is_empty() && text_width(f, bold, &candidate, size) > width {
                lines.push(std::mem::replace(&mut line, w));
            } else {
                line = candidate;
            }
        }
        lines.push(line);
    }
    lines
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Placement {
    pub pages: PageTarget,
    /// Coin haut-gauche, en fraction de la page affichée (0 à 1). Une
    /// fraction garde la même position relative sur des pages de tailles
    /// différentes (signature par lots).
    pub x: f64,
    pub y: f64,
    /// Taille en points : la signature garde sa taille réelle d'une page à
    /// l'autre.
    pub width: f64,
    pub height: f64,
    /// Rotation en degrés, sens horaire, autour du centre.
    #[serde(default)]
    pub rotation: f64,
    pub content: Content,
    /// Opacité de 0 à 1 (1 par défaut).
    #[serde(default)]
    pub opacity: Option<f64>,
    /// Mode « produit » : surlignage qui laisse voir le texte en dessous.
    #[serde(default)]
    pub multiply: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct SignOptions {
    pub placements: Vec<Placement>,
    /// Ajouter les modifications en mise à jour incrémentale.
    pub incremental: bool,
}

pub struct Sign;

fn parse_color(hex: &str) -> Result<[f64; 3]> {
    let h = hex.trim().trim_start_matches('#');
    if h.len() != 6 || !h.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err(Error::InvalidOptions(format!("couleur invalide : {hex}")));
    }
    let c = |i: usize| u8::from_str_radix(&h[i..i + 2], 16).map(|v| f64::from(v) / 255.0);
    match (c(0), c(2), c(4)) {
        (Ok(r), Ok(g), Ok(b)) => Ok([r, g, b]),
        _ => Err(Error::InvalidOptions(format!("couleur invalide : {hex}"))),
    }
}

pub fn validate_placement(p: &Placement) -> Result<()> {
    let finite = [p.x, p.y, p.width, p.height, p.rotation]
        .iter()
        .all(|v| v.is_finite());
    if !finite || !(-1.0..=2.0).contains(&p.x) || !(-1.0..=2.0).contains(&p.y) {
        return Err(Error::InvalidOptions("position hors de la page".into()));
    }
    if !(0.5..=5000.0).contains(&p.width) || !(0.5..=5000.0).contains(&p.height) {
        return Err(Error::InvalidOptions("taille d'élément invalide".into()));
    }
    if p.opacity.is_some_and(|o| !(0.0..=1.0).contains(&o)) {
        return Err(Error::InvalidOptions("opacité entre 0 et 1".into()));
    }
    match &p.content {
        Content::Svg {
            svg,
            color,
            keep_colors,
        } => {
            parse_color(color)?;
            svg::parse_opts(svg, *keep_colors)?;
        }
        Content::Text { text, color } => {
            parse_color(color)?;
            if text.chars().count() > 500 {
                return Err(Error::InvalidOptions("texte trop long".into()));
            }
        }
        Content::TextBox {
            text, size, color, ..
        } => {
            parse_color(color)?;
            if text.chars().count() > 20_000 || !(2.0..=400.0).contains(size) {
                return Err(Error::InvalidOptions(
                    "texte trop long ou taille hors limites (2 à 400 pt)".into(),
                ));
            }
        }
        Content::Vault { color, .. } => {
            parse_color(color)?;
        }
        Content::Image { path } => {
            if !path.is_file() {
                return Err(Error::InvalidOptions("image introuvable".into()));
            }
        }
    }
    if let PageTarget::Page { page: 0 } = p.pages {
        return Err(Error::InvalidOptions(
            "les pages sont numérotées à partir de 1".into(),
        ));
    }
    Ok(())
}

/// Encodage WinAnsi (police standard Helvetica). Les caractères hors de
/// ce jeu deviennent « ? ».
pub fn win_ansi(text: &str) -> Vec<u8> {
    text.chars()
        .map(|c| match c {
            '€' => 0x80,
            '‚' => 0x82,
            '„' => 0x84,
            '…' => 0x85,
            'Œ' => 0x8C,
            '‘' => 0x91,
            '’' => 0x92,
            '“' => 0x93,
            '”' => 0x94,
            '–' => 0x96,
            '—' => 0x97,
            'œ' => 0x9C,
            'Ÿ' => 0x9F,
            c if (c as u32) < 0x80 && !c.is_control() => c as u8,
            c if (0xA0..=0xFF).contains(&(c as u32)) => c as u32 as u8,
            _ => b'?',
        })
        .collect()
}

pub(crate) fn pdf_string_literal(bytes: &[u8]) -> Vec<u8> {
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

/// Crée le Form XObject d'un élément. Renvoie son identifiant et sa boîte
/// locale (coordonnées SVG, axe y vers le bas).
fn build_xobject(doc: &mut Document, p: &Placement) -> Result<(ObjectId, [f64; 4])> {
    let mut content: Vec<u8> = Vec::new();
    let mut resources = Dictionary::new();
    let (view_box, color) = match &p.content {
        Content::Vault { .. } => {
            return Err(Error::InvalidOptions(
                "signature de la bibliothèque non résolue : déverrouillez la bibliothèque".into(),
            ));
        }
        Content::Svg {
            svg,
            color,
            keep_colors,
        } => {
            let art = svg::parse_opts(svg, *keep_colors)?;
            content.extend_from_slice(art.ops.as_bytes());
            (art.view_box, parse_color(color)?)
        }
        Content::TextBox {
            text,
            family,
            bold,
            italic,
            size,
            color,
            align,
        } => {
            let font = doc.add_object(dictionary! {
                "Type" => "Font",
                "Subtype" => "Type1",
                "BaseFont" => base_font(*family, *bold, *italic),
                "Encoding" => "WinAnsiEncoding",
            });
            resources.set("Font", dictionary! { "F1" => font });
            let mut ops = String::from("BT\n/F1 ");
            fmt_num(&mut ops, *size);
            ops.push_str(" Tf\n");
            content.extend_from_slice(ops.as_bytes());
            let mut y = size * 0.9;
            for line in wrap_lines(text, *family, *bold, *size, p.width) {
                if y > p.height + size * 0.2 {
                    break;
                }
                let lw = text_width(*family, *bold, &line, *size);
                let x = match align {
                    Align::Left => 0.0,
                    Align::Center => (p.width - lw) / 2.0,
                    Align::Right => p.width - lw,
                };
                let mut tm = String::from("1 0 0 -1 ");
                fmt_num(&mut tm, x);
                tm.push(' ');
                fmt_num(&mut tm, y);
                tm.push_str(" Tm ");
                content.extend_from_slice(tm.as_bytes());
                content.extend_from_slice(&pdf_string_literal(&line));
                content.extend_from_slice(b" Tj\n");
                y += size * 1.2;
            }
            content.extend_from_slice(b"ET\n");
            ([0.0, 0.0, p.width, p.height], parse_color(color)?)
        }
        Content::Image { path } => {
            let (img, _) = crate::tools::watermark::image_xobject(doc, path)?;
            resources.set("XObject", dictionary! { "Im" => img });
            let mut ops = String::from("q ");
            for v in [p.width, 0.0, 0.0, -p.height, 0.0, p.height] {
                fmt_num(&mut ops, v);
                ops.push(' ');
            }
            ops.push_str("cm /Im Do Q\n");
            content.extend_from_slice(ops.as_bytes());
            ([0.0, 0.0, p.width, p.height], [0.0, 0.0, 0.0])
        }
        Content::Text { text, color } => {
            let size = p.height * 0.72;
            let font = doc.add_object(dictionary! {
                "Type" => "Font",
                "Subtype" => "Type1",
                "BaseFont" => "Helvetica",
                "Encoding" => "WinAnsiEncoding",
            });
            resources.set("Font", dictionary! { "F1" => font });
            let mut ops = String::from("BT\n/F1 ");
            fmt_num(&mut ops, size);
            // Matrice de texte retournée : la boîte locale a l'axe y vers le bas.
            ops.push_str(" Tf\n1 0 0 -1 0 ");
            fmt_num(&mut ops, p.height * 0.78);
            ops.push_str(" Tm\n");
            content.extend_from_slice(ops.as_bytes());
            content.extend_from_slice(&pdf_string_literal(&win_ansi(text)));
            content.extend_from_slice(b" Tj\nET\n");
            ([0.0, 0.0, p.width, p.height], parse_color(color)?)
        }
    };

    // Opacité et mode de fusion, puis couleur d'encre (rg et RG).
    let mut head = String::from("q\n");
    if p.opacity.is_some_and(|o| o < 1.0) || p.multiply {
        let mut gs = dictionary! { "Type" => "ExtGState" };
        if let Some(o) = p.opacity {
            gs.set("ca", Object::Real(o as f32));
            gs.set("CA", Object::Real(o as f32));
        }
        if p.multiply {
            gs.set("BM", "Multiply");
        }
        let gs = doc.add_object(gs);
        resources.set("ExtGState", dictionary! { "GS1" => gs });
        head.push_str("/GS1 gs\n");
    }
    for op in ["rg", "RG"] {
        for v in color {
            fmt_num(&mut head, v);
            head.push(' ');
        }
        head.push_str(op);
        head.push('\n');
    }
    let mut body = head.into_bytes();
    body.extend_from_slice(&content);
    body.extend_from_slice(b"Q\n");

    let [vx, vy, vw, vh] = view_box;
    let bbox: Vec<Object> = [vx, vy, vx + vw, vy + vh]
        .iter()
        .map(|v| Object::Real(*v as f32))
        .collect();
    let mut stream = Stream::new(
        dictionary! {
            "Type" => "XObject",
            "Subtype" => "Form",
            "BBox" => bbox,
            "Resources" => resources,
        },
        body,
    );
    let _ = stream.compress();
    Ok((doc.add_object(stream), view_box))
}

/// Matrice qui place la boîte locale dans le rectangle voulu de la page.
fn placement_matrix(
    view_box: [f64; 4],
    p: &Placement,
    page_w: f64,
    page_h: f64,
    to_user: Matrix,
) -> Matrix {
    let [vx, vy, vw, vh] = view_box;
    let left = p.x * page_w;
    let top = p.y * page_h;
    let (cx, cy) = (left + p.width / 2.0, top + p.height / 2.0);
    Matrix::translate(-vx, -vy)
        .then(Matrix::scale(p.width / vw, p.height / vh))
        .then(Matrix::translate(left - cx, top - cy))
        .then(Matrix::rotate(p.rotation))
        .then(Matrix::translate(cx, cy))
        .then(to_user)
}

fn deref_dict(doc: &Document, obj: &Object) -> Option<Dictionary> {
    match obj {
        Object::Dictionary(d) => Some(d.clone()),
        Object::Reference(id) => doc.get_dictionary(*id).ok().cloned(),
        _ => None,
    }
}

/// Ajoute les XObjects aux ressources propres de la page. Les ressources
/// partagées ou héritées sont copiées : les autres pages ne sont pas
/// touchées.
fn add_xobjects(doc: &mut Document, page: ObjectId, items: &[(String, ObjectId)]) -> Result<()> {
    let mut resources = inherited_attr(doc, page, b"Resources")
        .and_then(|o| deref_dict(doc, o))
        .unwrap_or_default();
    let mut xobjects = resources
        .get(b"XObject")
        .ok()
        .and_then(|o| deref_dict(doc, o))
        .unwrap_or_default();
    for (name, id) in items {
        xobjects.set(name.as_bytes().to_vec(), Object::Reference(*id));
    }
    resources.set("XObject", xobjects);
    let dict = doc
        .get_dictionary_mut(page)
        .map_err(|e| Error::Internal(e.to_string()))?;
    dict.set("Resources", resources);
    Ok(())
}

fn existing_xobject_names(doc: &Document, page: ObjectId) -> BTreeSet<Vec<u8>> {
    inherited_attr(doc, page, b"Resources")
        .and_then(|o| deref_dict(doc, o))
        .and_then(|r| r.get(b"XObject").ok().and_then(|o| deref_dict(doc, o)))
        .map(|x| x.iter().map(|(k, _)| k.clone()).collect())
        .unwrap_or_default()
}

fn content_refs(doc: &Document, page: ObjectId) -> Vec<Object> {
    match doc
        .get_dictionary(page)
        .ok()
        .and_then(|d| d.get(b"Contents").ok())
    {
        Some(Object::Reference(id)) => match doc.get_object(*id) {
            // Un tableau de flux peut lui-même être indirect.
            Ok(Object::Array(a)) => a.clone(),
            _ => vec![Object::Reference(*id)],
        },
        Some(Object::Array(a)) => a.clone(),
        _ => vec![],
    }
}

/// Rectangle (x0, y0, x1, y1) occupé par un placement, en espace
/// utilisateur PDF de sa page (pour le `/Rect` d'un champ de signature).
pub fn placement_user_rect(doc: &Document, page: ObjectId, p: &Placement) -> [f64; 4] {
    let g = page_geometry(doc, page);
    let m = placement_matrix(
        [0.0, 0.0, p.width, p.height],
        p,
        g.width,
        g.height,
        g.display_to_user,
    );
    let pts = [
        (0.0, 0.0),
        (p.width, 0.0),
        (0.0, p.height),
        (p.width, p.height),
    ]
    .map(|(x, y)| m.apply(x, y));
    let xs = pts.map(|q| q.0);
    let ys = pts.map(|q| q.1);
    [
        xs.iter().copied().fold(f64::MAX, f64::min),
        ys.iter().copied().fold(f64::MAX, f64::min),
        xs.iter().copied().fold(f64::MIN, f64::max),
        ys.iter().copied().fold(f64::MIN, f64::max),
    ]
}

/// Applique tous les éléments à `doc`, en place.
pub fn stamp(doc: &mut Document, placements: &[Placement]) -> Result<()> {
    let pages = doc.get_pages();
    let count = u32::try_from(pages.len()).unwrap_or(u32::MAX);
    let mut per_page: Vec<(u32, String)> = Vec::new();
    let mut per_page_xobjects: std::collections::BTreeMap<u32, Vec<(String, ObjectId)>> =
        Default::default();
    let mut counter = 0usize;

    for p in placements {
        let targets: Vec<u32> = match &p.pages {
            PageTarget::Page { page } => {
                if *page > count {
                    return Err(Error::PageOutOfRange { page: *page, count });
                }
                vec![*page]
            }
            PageTarget::All { exclude } => (1..=count).filter(|n| !exclude.contains(n)).collect(),
            PageTarget::First => vec![1],
            PageTarget::Last => vec![count],
        };
        if targets.is_empty() {
            continue;
        }
        let (xobject, view_box) = build_xobject(doc, p)?;
        for n in targets {
            let Some(&page_id) = pages.get(&n) else {
                continue;
            };
            let used = existing_xobject_names(doc, page_id);
            let name = loop {
                counter += 1;
                let candidate = format!("LbpSig{counter}");
                if !used.contains(candidate.as_bytes()) {
                    break candidate;
                }
            };
            let geom = page_geometry(doc, page_id);
            let m = placement_matrix(view_box, p, geom.width, geom.height, geom.display_to_user);
            let mut ops = String::from("q\n");
            for v in m.0 {
                fmt_num(&mut ops, v);
                ops.push(' ');
            }
            ops.push_str(&format!("cm\n/{name} Do\nQ\n"));
            per_page.push((n, ops));
            per_page_xobjects
                .entry(n)
                .or_default()
                .push((name, xobject));
        }
    }

    if per_page.is_empty() {
        return Ok(());
    }
    // Isole le contenu d'origine (q … Q) pour que son état graphique ne
    // déforme pas la signature.
    let open = doc.add_object(Stream::new(dictionary! {}, b"q\n".to_vec()));
    for (n, items) in per_page_xobjects {
        let Some(&page_id) = pages.get(&n) else {
            continue;
        };
        add_xobjects(doc, page_id, &items)?;
        let mut tail = String::from("Q\n");
        for (_, ops) in per_page.iter().filter(|(p, _)| *p == n) {
            tail.push_str(ops);
        }
        let mut stream = Stream::new(dictionary! {}, tail.into_bytes());
        let _ = stream.compress();
        let tail_id = doc.add_object(stream);
        let mut contents = vec![Object::Reference(open)];
        contents.extend(content_refs(doc, page_id));
        contents.push(Object::Reference(tail_id));
        doc.get_dictionary_mut(page_id)
            .map_err(|e| Error::Internal(e.to_string()))?
            .set("Contents", Object::Array(contents));
    }
    Ok(())
}

fn save_incremental(
    input: &InputFile,
    original: Document,
    signed: &Document,
    dest: &std::path::Path,
) -> Result<()> {
    let bytes = fs::read(&input.path).map_err(|e| Error::io(&input.path, e))?;
    let mut inc = IncrementalDocument::create_from(bytes, original);
    let prev = inc.get_prev_documents().clone();
    for (id, obj) in &signed.objects {
        if prev.objects.get(id) != Some(obj) {
            inc.new_document.objects.insert(*id, obj.clone());
        }
    }
    inc.new_document.max_id = signed.max_id;
    let file = fs::File::create(dest).map_err(|e| Error::io(dest, e))?;
    let mut w = BufWriter::new(file);
    inc.save_to(&mut w).map_err(|e| Error::io(dest, e))?;
    Ok(())
}

impl Tool for Sign {
    type Options = SignOptions;

    fn meta(&self) -> ToolMeta {
        ToolMeta {
            id: "sign",
            category: Category::Security,
            input_mode: InputMode::PerFile,
            accepts: super::images_to_pdf::PDF_OR_IMAGES,
            default_suffix: "_signe",
            path_options: &["placements.*.content.path"],
        }
    }

    fn validate(&self, options: &SignOptions) -> Result<()> {
        if options.placements.is_empty() {
            return Err(Error::InvalidOptions("aucun élément à poser".into()));
        }
        if options.placements.len() > 500 {
            return Err(Error::InvalidOptions("trop d'éléments".into()));
        }
        options.placements.iter().try_for_each(validate_placement)
    }

    fn run(
        &self,
        inputs: &[InputFile],
        options: &SignOptions,
        ctx: &RunContext<'_>,
    ) -> Result<Vec<Produced>> {
        let mut out = Vec::with_capacity(inputs.len());
        for input in inputs {
            ctx.cancel.check()?;
            ctx.progress.report(0, 2);
            let pdf = document::open(input)?;
            let signed_before = has_digital_signature(&pdf.doc);
            let mut doc = pdf.doc.clone();
            stamp(&mut doc, &options.placements)?;
            ctx.cancel.check()?;
            ctx.progress.report(1, 2);

            let dest = ctx.scratch.join(format!("{}.pdf", uuid::Uuid::new_v4()));
            let mut warnings = Vec::new();
            if options.incremental {
                save_incremental(input, pdf.doc, &doc, &dest)?;
                if signed_before {
                    warnings.push("digital_signature_appended".to_owned());
                }
            } else {
                document::save(&mut doc, &dest)?;
                if signed_before {
                    warnings.push("digital_signature_invalidated".to_owned());
                }
                if pdf.was_encrypted {
                    warnings.push("output_not_encrypted".to_owned());
                }
            }
            ctx.progress.report(2, 2);
            out.push(Produced {
                path: dest,
                file_name: input
                    .path
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_else(|| "document.pdf".into()),
                warnings,
                report: None,
            });
        }
        Ok(out)
    }
}

/// Modifier : l'éditeur de calques (texte, images, formes, dessin,
/// surlignage). Même moteur que la signature visuelle : les éléments sont
/// aplatis dans le contenu des pages.
pub struct Edit;

impl Tool for Edit {
    type Options = SignOptions;

    fn meta(&self) -> ToolMeta {
        ToolMeta {
            id: "edit",
            category: Category::Edit,
            input_mode: InputMode::PerFile,
            accepts: super::images_to_pdf::PDF_OR_IMAGES,
            default_suffix: "_modifie",
            path_options: &["placements.*.content.path"],
        }
    }

    fn validate(&self, options: &SignOptions) -> Result<()> {
        Sign.validate(options)
    }

    fn run(
        &self,
        inputs: &[InputFile],
        options: &SignOptions,
        ctx: &RunContext<'_>,
    ) -> Result<Vec<Produced>> {
        Sign.run(inputs, options, ctx)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn win_ansi_maps_french_text() {
        assert_eq!(win_ansi("Lu et approuvé"), b"Lu et approuv\xe9");
        assert_eq!(win_ansi("cœur €"), b"c\x9cur \x80");
        assert_eq!(win_ansi("日"), b"?");
        assert_eq!(pdf_string_literal(b"a(b)\\"), b"(a\\(b\\)\\\\)");
    }

    #[test]
    fn validation_rejects_bad_placements() {
        let base = Placement {
            pages: PageTarget::Page { page: 1 },
            x: 0.1,
            y: 0.1,
            width: 100.0,
            height: 40.0,
            rotation: 0.0,
            content: Content::Text {
                text: "x".into(),
                color: "#000000".into(),
            },
            opacity: None,
            multiply: false,
        };
        assert!(validate_placement(&base).is_ok());
        for bad in [
            Placement {
                width: f64::NAN,
                ..base.clone()
            },
            Placement {
                x: 9.0,
                ..base.clone()
            },
            Placement {
                pages: PageTarget::Page { page: 0 },
                ..base.clone()
            },
            Placement {
                content: Content::Text {
                    text: "x".into(),
                    color: "bleu".into(),
                },
                ..base.clone()
            },
            Placement {
                content: Content::Svg {
                    svg: "<svg".into(),
                    color: "#000000".into(),
                    keep_colors: false,
                },
                ..base.clone()
            },
        ] {
            assert!(validate_placement(&bad).is_err());
        }
    }
}
