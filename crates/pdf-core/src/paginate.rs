//! Découpe une page très haute (rendu d'une page web en une seule page) en
//! pages d'un format donné, avec marges. Le contenu reste vectoriel : chaque
//! page affiche, par découpage, une tranche du même Form XObject.

use lopdf::{dictionary, Document, Object, Stream};

use crate::error::{Error, Result};
use crate::svg::fmt_num;

/// `page` : largeur et hauteur de la page de sortie (points) ; `margin` :
/// marge en points.
pub fn paginate_tall(bytes: &[u8], page: (f64, f64), margin: f64) -> Result<Document> {
    let mut doc = Document::load_mem(bytes).map_err(|e| Error::MalformedPdf {
        path: "page web".into(),
        detail: e.to_string(),
    })?;
    let pages = doc.get_pages();
    let &first = pages.get(&1).ok_or_else(|| Error::MalformedPdf {
        path: "page web".into(),
        detail: "aucune page".into(),
    })?;
    let pd = doc
        .get_dictionary(first)
        .map_err(|e| Error::Internal(e.to_string()))?
        .clone();
    let mb: Vec<f64> = pd
        .get(b"MediaBox")
        .and_then(Object::as_array)
        .map(|a| {
            a.iter()
                .filter_map(|o| o.as_float().ok().map(f64::from))
                .collect()
        })
        .unwrap_or_default();
    let [x0, y0, x1, y1] = mb[..] else {
        return Err(Error::Internal("page sans MediaBox".into()));
    };
    let (w, h) = (x1 - x0, y1 - y0);
    if w <= 0.0 || h <= 0.0 {
        return Err(Error::Internal("page vide".into()));
    }
    let content = doc.get_page_content(first);
    let resources = match pd.get(b"Resources") {
        Ok(Object::Reference(id)) => doc.get_dictionary(*id).cloned().unwrap_or_default(),
        Ok(Object::Dictionary(d)) => d.clone(),
        _ => lopdf::Dictionary::new(),
    };
    let bbox: Vec<Object> = [x0, y0, x1, y1]
        .iter()
        .map(|v| Object::Real(*v as f32))
        .collect();
    let mut form = Stream::new(
        dictionary! { "Type" => "XObject", "Subtype" => "Form", "BBox" => bbox, "Resources" => resources },
        content,
    );
    let _ = form.compress();
    let form = doc.add_object(form);

    let (pw, ph) = page;
    let (aw, ah) = (pw - 2.0 * margin, ph - 2.0 * margin);
    if aw <= 10.0 || ah <= 10.0 {
        return Err(Error::InvalidOptions(
            "marges trop grandes pour le format".into(),
        ));
    }
    let scale = aw / w;
    let slice = ah / scale;
    let count = ((h / slice).ceil() as usize).clamp(1, 2000);
    let pages_id = doc.new_object_id();
    let mut kids = Vec::with_capacity(count);
    for i in 0..count {
        // Haut de la tranche i, en coordonnées du contenu (y vers le haut).
        let top = y1 - i as f64 * slice;
        let ty = (ph - margin) - scale * top;
        let mut ops = String::from("q ");
        for v in [margin, margin, aw, ah] {
            fmt_num(&mut ops, v);
            ops.push(' ');
        }
        ops.push_str("re W n ");
        for v in [scale, 0.0, 0.0, scale, margin - scale * x0, ty] {
            fmt_num(&mut ops, v);
            ops.push(' ');
        }
        ops.push_str("cm /Web Do Q");
        let content = doc.add_object(Stream::new(dictionary! {}, ops.into_bytes()));
        let p = doc.add_object(dictionary! {
            "Type" => "Page",
            "Parent" => pages_id,
            "MediaBox" => vec![0.into(), 0.into(), Object::Real(pw as f32), Object::Real(ph as f32)],
            "Resources" => dictionary! { "XObject" => dictionary! { "Web" => form } },
            "Contents" => content,
        });
        kids.push(Object::Reference(p));
    }
    doc.objects.insert(pages_id, Object::Dictionary(dictionary! { "Type" => "Pages", "Kids" => kids, "Count" => i64::try_from(count).unwrap_or(1) }));
    let catalog = doc.add_object(dictionary! { "Type" => "Catalog", "Pages" => pages_id });
    doc.trailer.set("Root", catalog);
    doc.prune_objects();
    doc.renumber_objects();
    Ok(doc)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tall(height: i64) -> Vec<u8> {
        let mut doc = Document::with_version("1.7");
        let pages = doc.new_object_id();
        let content = doc.add_object(Stream::new(
            dictionary! {},
            b"0 0 1 rg 10 10 580 100 re f".to_vec(),
        ));
        let page = doc.add_object(dictionary! { "Type" => "Page", "Parent" => pages, "MediaBox" => vec![0.into(), 0.into(), 600.into(), height.into()], "Contents" => content });
        doc.objects.insert(
            pages,
            Object::Dictionary(
                dictionary! { "Type" => "Pages", "Kids" => vec![page.into()], "Count" => 1 },
            ),
        );
        let cat = doc.add_object(dictionary! { "Type" => "Catalog", "Pages" => pages });
        doc.trailer.set("Root", cat);
        let mut out = Vec::new();
        doc.save_to(&mut out).unwrap();
        out
    }

    #[test]
    fn splits_tall_page_into_a4() {
        // 600 pt de large → 535 pt utiles (marges de 30) : facteur ≈ 0,89 ;
        // hauteur utile 781 pt → tranche ≈ 876 pt de contenu.
        let doc = paginate_tall(&tall(3000), (595.0, 841.0), 30.0).unwrap();
        assert_eq!(doc.get_pages().len(), 4);
        let short = paginate_tall(&tall(400), (595.0, 841.0), 30.0).unwrap();
        assert_eq!(short.get_pages().len(), 1);
        assert!(paginate_tall(b"pas un pdf", (595.0, 841.0), 30.0).is_err());
        assert!(paginate_tall(&tall(400), (100.0, 100.0), 60.0).is_err());
    }
}
