#![allow(clippy::unwrap_used, clippy::expect_used)] // tests : un échec doit paniquer
#![cfg(feature = "pdfium")]

use std::path::{Path, PathBuf};

use lopdf::content::{Content, Operation};
use lopdf::{dictionary, Document, Object, Stream};
use pdf_core::progress::{CancelToken, NoProgress};
use pdf_core::raster;
use pdf_core::tools::compare::{compare, Compare, CompareOptions, DiffKind};
use pdf_core::{InputFile, RunContext, Tool};

fn pdfium() -> bool {
    match raster::init(None) {
        Ok(_) => true,
        Err(e) if std::env::var_os("LABOITEPDF_REQUIRE_PDFIUM").is_some() => panic!("{e}"),
        Err(_) => false,
    }
}

fn doc(dir: &Path, name: &str, pages: &[&[&str]]) -> PathBuf {
    let mut doc = Document::with_version("1.7");
    let pages_id = doc.new_object_id();
    let font = doc.add_object(dictionary! { "Type" => "Font", "Subtype" => "Type1", "BaseFont" => "Helvetica", "Encoding" => "WinAnsiEncoding" });
    let mut kids = vec![];
    for lines in pages {
        let mut ops = vec![];
        for (i, l) in lines.iter().enumerate() {
            ops.extend([
                Operation::new("BT", vec![]),
                Operation::new("Tf", vec!["F1".into(), 12.into()]),
                Operation::new("Td", vec![60.into(), (760 - 20 * i as i64).into()]),
                Operation::new("Tj", vec![Object::string_literal(*l)]),
                Operation::new("ET", vec![]),
            ]);
        }
        let c = doc.add_object(Stream::new(
            dictionary! {},
            Content { operations: ops }.encode().unwrap(),
        ));
        let p = doc.add_object(dictionary! { "Type" => "Page", "Parent" => pages_id, "MediaBox" => vec![0.into(), 0.into(), 595.into(), 842.into()], "Contents" => c });
        kids.push(p.into());
    }
    let count = kids.len() as i64;
    doc.objects.insert(pages_id, Object::Dictionary(dictionary! { "Type" => "Pages", "Kids" => kids, "Count" => count, "Resources" => dictionary! { "Font" => dictionary! { "F1" => font } } }));
    let cat = doc.add_object(dictionary! { "Type" => "Catalog", "Pages" => pages_id });
    doc.trailer.set("Root", cat);
    let path = dir.join(name);
    doc.save(&path).unwrap();
    path
}

fn pair(dir: &Path) -> (PathBuf, PathBuf) {
    let old = doc(
        dir,
        "v1.pdf",
        &[
            &[
                "Le loyer mensuel est de 800 euros.",
                "Ligne supprimee ensuite.",
                "Fin du contrat.",
            ],
            &["Annexe identique."],
        ],
    );
    let new = doc(
        dir,
        "v2.pdf",
        &[
            &[
                "Le loyer mensuel est de 950 euros.",
                "Fin du contrat.",
                "Clause ajoutee.",
            ],
            &["Annexe identique."],
        ],
    );
    (old, new)
}

#[test]
fn text_differences_are_found_with_their_zones() {
    if !pdfium() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let (old, new) = pair(dir.path());
    let cmp = compare(&InputFile::new(&old), &InputFile::new(&new)).unwrap();
    let d = &cmp.differences;
    assert_eq!(d.len(), 3, "{d:#?}");
    assert_eq!(
        (d[0].kind, d[0].old_text.as_str(), d[0].new_text.as_str()),
        (DiffKind::Changed, "800", "950")
    );
    assert_eq!(
        (d[1].kind, d[1].old_text.as_str()),
        (DiffKind::Removed, "Ligne supprimee ensuite.")
    );
    assert_eq!(
        (d[2].kind, d[2].new_text.as_str()),
        (DiffKind::Added, "Clause ajoutee.")
    );
    // Zone du montant modifié : sur la première ligne, à droite de la marge.
    let z = d[0].new_zones[0];
    assert_eq!(z.page, 1);
    assert!(z.x > 0.2 && z.x < 0.6 && z.y > 0.05 && z.y < 0.12, "{z:?}");
    assert!(d[1].new_zones.is_empty() && d[1].new_page == Some(1));
    assert_eq!(
        (cmp.old_pages, cmp.new_pages, cmp.approximate),
        (2, 2, false)
    );
}

#[test]
fn report_lists_and_highlights_differences() {
    if !pdfium() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let (old, new) = pair(dir.path());
    let ctx = RunContext {
        progress: &NoProgress,
        cancel: &CancelToken::new(),
        scratch: dir.path(),
    };
    let out = Compare
        .run(
            &[InputFile::new(&old), InputFile::new(&new)],
            &CompareOptions::default(),
            &ctx,
        )
        .unwrap();
    let texts = raster::page_texts(&InputFile::new(&out[0].path)).unwrap();
    assert_eq!(texts.len(), 3, "synthèse + deux pages");
    assert!(
        texts[0].contains("3 différence(s)")
            && texts[0].contains("Supprimé")
            && texts[0].contains("+ Clause ajoutee."),
        "{}",
        texts[0]
    );
    assert!(texts[1].contains("950 euros"));
    let report = Document::load(&out[0].path).unwrap();
    let content =
        String::from_utf8_lossy(&report.get_page_content(report.get_pages()[&2])).into_owned();
    assert!(content.contains("re f"), "surlignage sur la page modifiée");
    // Un seul fichier : erreur claire.
    assert!(Compare
        .run(&[InputFile::new(&old)], &CompareOptions::default(), &ctx)
        .is_err());
}
