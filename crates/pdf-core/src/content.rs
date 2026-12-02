//! Ajout de contenu par-dessus une page existante, sans toucher aux autres
//! pages : ressources copiées si elles sont partagées ou héritées, contenu
//! d'origine isolé entre `q` et `Q`.

use std::collections::BTreeSet;

use lopdf::{dictionary, Dictionary, Document, Object, ObjectId, Stream};

use crate::document::inherited_attr;
use crate::error::{Error, Result};

fn deref(doc: &Document, obj: &Object) -> Option<Dictionary> {
    match obj {
        Object::Dictionary(d) => Some(d.clone()),
        Object::Reference(id) => doc.get_dictionary(*id).ok().cloned(),
        _ => None,
    }
}

/// Noms déjà utilisés dans une catégorie de ressources (`Font`, `XObject`).
pub fn resource_names(doc: &Document, page: ObjectId, category: &[u8]) -> BTreeSet<Vec<u8>> {
    inherited_attr(doc, page, b"Resources")
        .and_then(|o| deref(doc, o))
        .and_then(|r| r.get(category).ok().and_then(|o| deref(doc, o)))
        .map(|x| x.iter().map(|(k, _)| k.clone()).collect())
        .unwrap_or_default()
}

/// Nom libre `prefixN` dans une catégorie de ressources de la page.
pub fn free_name(doc: &Document, page: ObjectId, category: &[u8], prefix: &str) -> String {
    let used = resource_names(doc, page, category);
    (1..)
        .map(|n| format!("{prefix}{n}"))
        .find(|c| !used.contains(c.as_bytes()))
        .unwrap_or_else(|| prefix.to_owned())
}

/// Ajoute des ressources propres à la page. Les ressources partagées ou
/// héritées sont copiées : les autres pages ne sont pas modifiées.
pub fn add_resources(
    doc: &mut Document,
    page: ObjectId,
    category: &[u8],
    items: &[(String, Object)],
) -> Result<()> {
    let mut resources = inherited_attr(doc, page, b"Resources")
        .and_then(|o| deref(doc, o))
        .unwrap_or_default();
    let mut sub = resources
        .get(category)
        .ok()
        .and_then(|o| deref(doc, o))
        .unwrap_or_default();
    for (name, value) in items {
        sub.set(name.as_bytes().to_vec(), value.clone());
    }
    resources.set(category.to_vec(), sub);
    doc.get_dictionary_mut(page)
        .map_err(|e| Error::Internal(e.to_string()))?
        .set("Resources", resources);
    Ok(())
}

fn content_refs(doc: &Document, page: ObjectId) -> Vec<Object> {
    match doc
        .get_dictionary(page)
        .ok()
        .and_then(|d| d.get(b"Contents").ok())
    {
        Some(Object::Reference(id)) => match doc.get_object(*id) {
            Ok(Object::Array(a)) => a.clone(),
            _ => vec![Object::Reference(*id)],
        },
        Some(Object::Array(a)) => a.clone(),
        _ => vec![],
    }
}

/// Dessine `ops` au-dessus du contenu existant de la page.
pub fn append_over(doc: &mut Document, page: ObjectId, ops: &[u8]) -> Result<()> {
    let open = doc.add_object(Stream::new(dictionary! {}, b"q\n".to_vec()));
    let mut tail = b"Q\n".to_vec();
    tail.extend_from_slice(ops);
    let mut stream = Stream::new(dictionary! {}, tail);
    let _ = stream.compress();
    let tail_id = doc.add_object(stream);
    let mut contents = vec![Object::Reference(open)];
    contents.extend(content_refs(doc, page));
    contents.push(Object::Reference(tail_id));
    doc.get_dictionary_mut(page)
        .map_err(|e| Error::Internal(e.to_string()))?
        .set("Contents", Object::Array(contents));
    Ok(())
}

/// Dessine `ops` sous le contenu existant de la page (filigrane en
/// arrière-plan). Un contenu d'origine avec un fond opaque le masquera.
pub fn prepend_under(doc: &mut Document, page: ObjectId, ops: &[u8]) -> Result<()> {
    let mut body = b"q\n".to_vec();
    body.extend_from_slice(ops);
    body.extend_from_slice(b"Q\n");
    let mut stream = Stream::new(dictionary! {}, body);
    let _ = stream.compress();
    let first = doc.add_object(stream);
    let mut contents = vec![Object::Reference(first)];
    contents.extend(content_refs(doc, page));
    doc.get_dictionary_mut(page)
        .map_err(|e| Error::Internal(e.to_string()))?
        .set("Contents", Object::Array(contents));
    Ok(())
}
