//! Moteur d'assemblage de pages, commun à Fusionner, Diviser et Organiser.
//!
//! À partir de documents sources et d'un plan (page k du document i, avec
//! une rotation supplémentaire, ou une page blanche), construit un nouveau
//! document :
//! - les objets des sources sont renumérotés pour éviter les collisions ;
//! - chaque page du plan est une copie de la page source, avec ses
//!   attributs hérités rendus explicites (on peut donc dupliquer une page) ;
//! - les liens internes et les signets sont redirigés vers les nouvelles
//!   pages, ou retirés si leur page cible n'est pas conservée ;
//! - les objets devenus inutiles sont élagués : un extrait de 2 pages d'un
//!   PDF de 500 pages ne garde que ce qui lui sert.

use std::collections::{BTreeMap, HashMap, HashSet};

use lopdf::{dictionary, Bookmark, Dictionary, Document, Object, ObjectId, Stream};

use crate::document::{inherited_attr, page_rotation};
use crate::error::{Error, Result};

#[derive(Debug, Clone, PartialEq)]
pub enum PlanPage {
    /// Page `page` (à partir de 1) de la source `src`, tournée en plus de
    /// `rotate` degrés (multiple de 90).
    Page { src: usize, page: u32, rotate: i64 },
    /// Page blanche, en points.
    Blank { width: f64, height: f64 },
}

/// Signet de premier niveau ajouté pour une source (fusion).
#[derive(Debug, Clone)]
pub struct SourceBookmark {
    pub src: usize,
    pub title: String,
    /// Reprendre sous ce signet les signets d'origine du document.
    pub keep_children: bool,
}

#[derive(Debug, Clone, Default)]
pub struct AssembleOptions {
    pub bookmarks: Vec<SourceBookmark>,
    /// Conserver les signets d'origine même sans signet de source (division,
    /// organisation) : ceux qui pointent vers une page retirée sont omis.
    pub keep_outlines: bool,
}

/// Attributs de page hérités de l'arbre des pages.
const INHERITABLE: [&[u8]; 4] = [b"Resources", b"MediaBox", b"CropBox", b"Rotate"];

struct Loaded {
    /// Numéro de page → identifiant (après renumérotation).
    pages: BTreeMap<u32, ObjectId>,
    catalog: Option<Dictionary>,
}

fn malformed(detail: impl Into<String>) -> Error {
    Error::MalformedPdf {
        path: "document".into(),
        detail: detail.into(),
    }
}

/// Page cible d'une destination (`[page /XYZ …]`) ou d'une action GoTo.
fn dest_page(doc: &Document, obj: &Object) -> Option<ObjectId> {
    let resolved = match obj {
        Object::Reference(id) => doc.get_object(*id).ok()?,
        other => other,
    };
    match resolved {
        Object::Array(a) => a.first()?.as_reference().ok(),
        Object::Dictionary(d) => d.get(b"D").ok().and_then(|o| dest_page(doc, o)),
        _ => None,
    }
}

fn remap_dest(obj: &Object, doc: &Document, map: &HashMap<ObjectId, ObjectId>) -> Option<Object> {
    let resolved = match obj {
        Object::Reference(id) => doc.get_object(*id).ok()?.clone(),
        other => other.clone(),
    };
    match resolved {
        Object::Array(mut a) => {
            let target = a.first()?.as_reference().ok()?;
            let new = map.get(&target)?;
            a[0] = Object::Reference(*new);
            Some(Object::Array(a))
        }
        _ => None,
    }
}

/// Copie les annotations de la page en redirigeant `/P`, `/Dest` et les
/// actions GoTo. Les widgets de formulaire sont retirés si `keep_widgets`
/// est faux (champs non repris), de même que les liens vers des pages
/// absentes.
fn copy_annotations(
    out: &mut Document,
    annots: &Object,
    new_page: ObjectId,
    map: &HashMap<ObjectId, ObjectId>,
    keep_widgets: bool,
) -> Vec<Object> {
    let list = match annots {
        Object::Reference(id) => out
            .get_object(*id)
            .and_then(Object::as_array)
            .cloned()
            .unwrap_or_default(),
        Object::Array(a) => a.clone(),
        _ => vec![],
    };
    let mut kept = Vec::new();
    for item in list {
        let Ok(id) = item.as_reference() else {
            continue;
        };
        let Ok(mut d) = out.get_dictionary(id).cloned() else {
            continue;
        };
        let subtype = d
            .get(b"Subtype")
            .and_then(Object::as_name)
            .map(<[u8]>::to_vec)
            .unwrap_or_default();
        if subtype == b"Widget" && !keep_widgets {
            continue;
        }
        // Les « Popup » relient les annotations entre elles : on les retire
        // pour ne pas garder d'anciennes pages en vie. Le `/Parent` d'un
        // widget, lui, est son champ de formulaire : on le garde.
        d.remove(b"Popup");
        if subtype != b"Widget" {
            d.remove(b"Parent");
        }
        d.set("P", Object::Reference(new_page));
        if let Ok(dest) = d.get(b"Dest").cloned() {
            match remap_dest(&dest, out, map) {
                Some(nd) => d.set("Dest", nd),
                None => continue,
            }
        }
        if let Ok(action) = d.get(b"A").cloned() {
            let action = match &action {
                Object::Reference(aid) => out.get_dictionary(*aid).cloned().ok(),
                Object::Dictionary(ad) => Some(ad.clone()),
                _ => None,
            };
            if let Some(mut ad) = action {
                if ad
                    .get(b"S")
                    .and_then(Object::as_name)
                    .is_ok_and(|s| s == b"GoTo")
                {
                    match ad.get(b"D").ok().and_then(|o| remap_dest(o, out, map)) {
                        Some(nd) => ad.set("D", nd),
                        None => continue,
                    }
                    d.set("A", ad);
                }
            }
        }
        // Modifiée sur place : l'arbre des champs pointe vers cet objet.
        out.objects.insert(id, Object::Dictionary(d));
        kept.push(Object::Reference(id));
    }
    kept
}

/// Signets d'origine (titre, page) d'un document, en arbre.
struct OutlineItem {
    title: String,
    page: Option<ObjectId>,
    children: Vec<OutlineItem>,
}

fn title_of(o: Option<&Object>) -> String {
    match o {
        Some(Object::String(b, _)) if b.starts_with(&[0xFE, 0xFF]) => {
            let units: Vec<u16> = b[2..]
                .as_chunks::<2>()
                .0
                .iter()
                .map(|c| u16::from_be_bytes(*c))
                .collect();
            String::from_utf16_lossy(&units)
        }
        Some(Object::String(b, _)) => b.iter().map(|&c| c as char).collect(),
        _ => String::new(),
    }
}

fn read_outlines(
    doc: &Document,
    first: Option<ObjectId>,
    depth: usize,
    budget: &mut usize,
) -> Vec<OutlineItem> {
    let mut items = Vec::new();
    let mut cur = first;
    let mut seen = HashSet::new();
    while let Some(id) = cur {
        if depth > 32 || *budget == 0 || !seen.insert(id) {
            break;
        }
        *budget -= 1;
        let Ok(d) = doc.get_dictionary(id) else { break };
        let page = d
            .get(b"Dest")
            .ok()
            .or_else(|| d.get(b"A").ok())
            .and_then(|o| dest_page(doc, o));
        let first_child = d.get(b"First").and_then(Object::as_reference).ok();
        items.push(OutlineItem {
            title: title_of(d.get(b"Title").ok()),
            page,
            children: read_outlines(doc, first_child, depth + 1, budget),
        });
        cur = d.get(b"Next").and_then(Object::as_reference).ok();
    }
    items
}

fn add_outline_items(
    out: &mut Document,
    items: &[OutlineItem],
    parent: Option<u32>,
    map: &HashMap<ObjectId, ObjectId>,
    fallback: Option<ObjectId>,
) {
    for item in items {
        let target = item.page.and_then(|p| map.get(&p).copied());
        // Un signet dont la page a disparu est omis, mais ses enfants sont
        // rattachés au parent s'ils pointent encore quelque part.
        match target.or(if item.children.is_empty() {
            None
        } else {
            fallback
        }) {
            Some(page) if target.is_some() => {
                let id = out.add_bookmark(
                    Bookmark::new(item.title.clone(), [0.0, 0.0, 0.0], 0, page),
                    parent,
                );
                add_outline_items(out, &item.children, Some(id), map, Some(page));
            }
            _ => add_outline_items(out, &item.children, parent, map, fallback),
        }
    }
}

pub fn assemble(
    sources: &[Document],
    plan: &[PlanPage],
    opts: &AssembleOptions,
) -> Result<Document> {
    if plan.is_empty() {
        return Err(Error::InvalidOptions("aucune page à produire".into()));
    }
    let version = sources
        .iter()
        .map(|d| d.version.as_str())
        .max()
        .unwrap_or("1.7")
        .to_owned();
    let mut out = Document::with_version(version);
    let mut loaded: Vec<Loaded> = Vec::with_capacity(sources.len());
    let mut outlines: Vec<Vec<OutlineItem>> = Vec::with_capacity(sources.len());

    for src in sources {
        let mut doc = src.clone();
        doc.renumber_objects_with(out.max_id + 1);
        let pages = doc.get_pages();
        let catalog = doc.catalog().ok().cloned();
        let first = catalog
            .as_ref()
            .and_then(|c| c.get(b"Outlines").ok())
            .and_then(|o| match o {
                Object::Reference(id) => doc.get_dictionary(*id).ok(),
                Object::Dictionary(d) => Some(d),
                _ => None,
            })
            .and_then(|d| d.get(b"First").and_then(Object::as_reference).ok());
        let mut budget = 10_000;
        outlines.push(read_outlines(&doc, first, 0, &mut budget));
        // Attributs hérités rendus explicites sur chaque page.
        for id in pages.values() {
            let inherited: Vec<(&[u8], Object)> = INHERITABLE
                .iter()
                .filter_map(|k| inherited_attr(&doc, *id, k).map(|v| (*k, v.clone())))
                .collect();
            if let Ok(d) = doc.get_dictionary_mut(*id) {
                for (k, v) in inherited {
                    d.set(k.to_vec(), v);
                }
            }
        }
        out.max_id = out.max_id.max(doc.max_id);
        out.objects.extend(std::mem::take(&mut doc.objects));
        loaded.push(Loaded { pages, catalog });
    }

    // Toutes les sources dont chaque page est reprise une fois, dans
    // l'ordre : leurs champs de formulaire peuvent être conservés.
    let complete: HashSet<usize> = (0..sources.len())
        .filter(|&i| {
            let used: Vec<u32> = plan
                .iter()
                .filter_map(|p| match p {
                    PlanPage::Page { src, page, .. } if *src == i => Some(*page),
                    _ => None,
                })
                .collect();
            let n = u32::try_from(loaded[i].pages.len()).unwrap_or(0);
            used == (1..=n).collect::<Vec<_>>()
        })
        .collect();

    let pages_id = out.new_object_id();
    let mut kids = Vec::with_capacity(plan.len());
    // Ancienne page → première nouvelle copie (liens, signets).
    let mut map: HashMap<ObjectId, ObjectId> = HashMap::new();
    let mut pending_annots: Vec<(ObjectId, Object, bool)> = Vec::new();

    for item in plan {
        let new_id = match item {
            PlanPage::Page { src, page, rotate } => {
                let l = loaded
                    .get(*src)
                    .ok_or_else(|| Error::InvalidOptions(format!("source {src} inconnue")))?;
                let count = u32::try_from(l.pages.len()).unwrap_or(u32::MAX);
                let old = *l
                    .pages
                    .get(page)
                    .ok_or(Error::PageOutOfRange { page: *page, count })?;
                let effective = page_rotation(&out, old);
                let mut d = out
                    .get_dictionary(old)
                    .map_err(|e| malformed(e.to_string()))?
                    .clone();
                d.set("Parent", Object::Reference(pages_id));
                d.set("Rotate", (effective + rotate).rem_euclid(360));
                for key in [&b"B"[..], b"StructParents", b"Thumb"] {
                    d.remove(key);
                }
                let annots = d.remove(b"Annots");
                let new_id = out.add_object(d);
                map.entry(old).or_insert(new_id);
                if let Some(a) = annots {
                    pending_annots.push((new_id, a, complete.contains(src)));
                }
                new_id
            }
            PlanPage::Blank { width, height } => {
                let content = out.add_object(Stream::new(dictionary! {}, Vec::new()));
                out.add_object(dictionary! {
                    "Type" => "Page",
                    "Parent" => pages_id,
                    "MediaBox" => vec![0.into(), 0.into(), Object::Real(*width as f32), Object::Real(*height as f32)],
                    "Resources" => dictionary! {},
                    "Contents" => content,
                })
            }
        };
        kids.push(Object::Reference(new_id));
    }

    for (page, annots, keep_widgets) in pending_annots {
        let kept = copy_annotations(&mut out, &annots, page, &map, keep_widgets);
        if !kept.is_empty() {
            if let Ok(d) = out.get_dictionary_mut(page) {
                d.set("Annots", kept);
            }
        }
    }

    out.objects.insert(
        pages_id,
        Object::Dictionary(dictionary! {
            "Type" => "Pages",
            "Kids" => kids.clone(),
            "Count" => i64::try_from(kids.len()).unwrap_or(i64::MAX),
        }),
    );

    let mut catalog = dictionary! { "Type" => "Catalog", "Pages" => pages_id };

    // Formulaires des sources reprises en entier.
    let mut fields = Vec::new();
    let mut acro_base: Option<Dictionary> = None;
    for &i in &complete {
        let Some(acro) = loaded[i]
            .catalog
            .as_ref()
            .and_then(|c| c.get(b"AcroForm").ok())
            .and_then(|o| match o {
                Object::Reference(id) => out.get_dictionary(*id).ok().cloned(),
                Object::Dictionary(d) => Some(d.clone()),
                _ => None,
            })
        else {
            continue;
        };
        if let Ok(f) = acro.get(b"Fields").and_then(Object::as_array) {
            fields.extend(f.iter().cloned());
        }
        acro_base.get_or_insert(acro);
    }
    if let Some(mut acro) = acro_base {
        // Les widgets pointent désormais vers les copies des pages.
        for f in &fields {
            remap_widget_pages(&mut out, f, &map, 0);
        }
        acro.set("Fields", fields);
        catalog.set("AcroForm", acro);
    }

    // Signets.
    for b in &opts.bookmarks {
        let first_page = plan.iter().find_map(|p| match p {
            PlanPage::Page { src, page, .. } if *src == b.src => loaded[*src]
                .pages
                .get(page)
                .and_then(|o| map.get(o))
                .copied(),
            _ => None,
        });
        if let Some(page) = first_page {
            let parent = out.add_bookmark(
                Bookmark::new(b.title.clone(), [0.0, 0.0, 0.0], 0, page),
                None,
            );
            if b.keep_children {
                if let Some(items) = outlines.get(b.src) {
                    add_outline_items(&mut out, items, Some(parent), &map, None);
                }
            }
        }
    }
    if opts.bookmarks.is_empty() && opts.keep_outlines {
        for items in &outlines {
            add_outline_items(&mut out, items, None, &map, None);
        }
    }
    let catalog_id = out.add_object(catalog);
    out.trailer.set("Root", catalog_id);
    if let Some(outline) = out.build_outline() {
        if let Ok(c) = out.get_dictionary_mut(catalog_id) {
            c.set("Outlines", outline);
            c.set("PageMode", "UseOutlines");
        }
    }
    out.prune_objects();
    // Numéros d'objets compacts après l'élagage.
    out.renumber_objects();
    Ok(out)
}

fn remap_widget_pages(
    out: &mut Document,
    field: &Object,
    map: &HashMap<ObjectId, ObjectId>,
    depth: usize,
) {
    let Ok(id) = field.as_reference() else { return };
    if depth > 32 {
        return;
    }
    let kids = out
        .get_dictionary(id)
        .ok()
        .and_then(|d| d.get(b"Kids").ok())
        .and_then(|k| k.as_array().ok())
        .cloned();
    if let Ok(d) = out.get_dictionary_mut(id) {
        if let Some(new) = d
            .get(b"P")
            .and_then(Object::as_reference)
            .ok()
            .and_then(|p| map.get(&p))
        {
            d.set("P", Object::Reference(*new));
        }
    }
    for k in kids.unwrap_or_default() {
        remap_widget_pages(out, &k, map, depth + 1);
    }
}

/// Plan de toutes les pages d'une source, dans l'ordre.
pub fn all_pages(src: usize, count: u32, rotate: i64) -> Vec<PlanPage> {
    (1..=count)
        .map(|page| PlanPage::Page { src, page, rotate })
        .collect()
}
