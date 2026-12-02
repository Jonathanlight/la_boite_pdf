#![allow(clippy::unwrap_used, clippy::expect_used)] // tests : un échec doit paniquer

use std::path::{Path, PathBuf};

use lopdf::content::{Content, Operation};
use lopdf::{dictionary, Document, Object, Stream};
use pdf_core::pdfa::{check, Level};
use pdf_core::progress::{CancelToken, NoProgress};
use pdf_core::tools::pdfa::{Pdfa, PdfaOptions};
use pdf_core::{Error, InputFile, Produced, RunContext, Tool};

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fixtures")
        .join(name)
}

fn run(input: &Path, level: Level, dir: &Path) -> pdf_core::Result<Produced> {
    let ctx = RunContext {
        progress: &NoProgress,
        cancel: &CancelToken::new(),
        scratch: dir,
    };
    let out = Pdfa
        .run(&[InputFile::new(input)], &PdfaOptions { level }, &ctx)?
        .remove(0);
    // La CI valide ces fichiers avec veraPDF.
    if let Some(keep) = std::env::var_os("LABOITEPDF_PDFA_OUT") {
        let name = format!(
            "{}-{}.pdf",
            input.file_stem().unwrap().to_string_lossy(),
            match level {
                Level::A1b => "1b",
                Level::A2b => "2b",
                Level::A3b => "3b",
            }
        );
        std::fs::create_dir_all(&keep).unwrap();
        std::fs::copy(&out.path, Path::new(&keep).join(name)).unwrap();
    }
    Ok(out)
}

/// Texte en Helvetica et Times non incorporées, accents, date et auteur.
fn plain(dir: &Path, transparent: bool) -> PathBuf {
    let mut doc = Document::with_version("1.5");
    let pages_id = doc.new_object_id();
    let helv = doc.add_object(dictionary! { "Type" => "Font", "Subtype" => "Type1", "BaseFont" => "Helvetica", "Encoding" => "WinAnsiEncoding" });
    let times = doc.add_object(
        dictionary! { "Type" => "Font", "Subtype" => "Type1", "BaseFont" => "Times-Bold" },
    );
    let mut ops = vec![
        Operation::new("BT", vec![]),
        Operation::new("Tf", vec!["F1".into(), 14.into()]),
        Operation::new("Td", vec![60.into(), 760.into()]),
        Operation::new(
            "Tj",
            vec![Object::String(
                b"Re\xe7u le 3 mai \x80 l'\xe9t\xe9".to_vec(),
                lopdf::StringFormat::Literal,
            )],
        ),
        Operation::new("Tf", vec!["F2".into(), 18.into()]),
        Operation::new("Td", vec![0.into(), (-30).into()]),
        Operation::new("Tj", vec![Object::string_literal("Titre en Times")]),
        Operation::new("ET", vec![]),
    ];
    let mut resources = dictionary! { "Font" => dictionary! { "F1" => helv, "F2" => times } };
    if transparent {
        let gs = doc.add_object(dictionary! { "Type" => "ExtGState", "ca" => 0.5 });
        resources.set("ExtGState", dictionary! { "G" => gs });
        ops.extend([
            Operation::new("gs", vec!["G".into()]),
            Operation::new("re", vec![50.into(), 50.into(), 100.into(), 100.into()]),
            Operation::new("f", vec![]),
        ]);
    }
    let c = doc.add_object(Stream::new(
        dictionary! {},
        Content { operations: ops }.encode().unwrap(),
    ));
    let page = doc.add_object(dictionary! { "Type" => "Page", "Parent" => pages_id, "MediaBox" => vec![0.into(), 0.into(), 595.into(), 842.into()], "Contents" => c, "Resources" => resources });
    doc.objects.insert(
        pages_id,
        Object::Dictionary(
            dictionary! { "Type" => "Pages", "Kids" => vec![page.into()], "Count" => 1 },
        ),
    );
    let js = doc.add_object(
        dictionary! { "S" => "JavaScript", "JS" => Object::string_literal("app.alert(1)") },
    );
    let cat = doc
        .add_object(dictionary! { "Type" => "Catalog", "Pages" => pages_id, "OpenAction" => js });
    doc.trailer.set("Root", cat);
    let info = doc.add_object(dictionary! { "Author" => Object::String(b"\xc9quipe".to_vec(), lopdf::StringFormat::Literal), "CreationDate" => Object::string_literal("D:20240131101500+01'00'"), "Custom" => Object::string_literal("x") });
    doc.trailer.set("Info", info);
    let path = dir.join(if transparent {
        "transparent.pdf"
    } else {
        "plain.pdf"
    });
    doc.save(&path).unwrap();
    path
}

#[test]
fn every_level_embeds_fonts_and_writes_metadata() {
    let dir = tempfile::tempdir().unwrap();
    let src = plain(dir.path(), false);
    for level in [Level::A1b, Level::A2b, Level::A3b] {
        let out = run(&src, level, dir.path()).unwrap();
        let doc = Document::load(&out.path).unwrap();
        assert!(check(&doc, level).is_empty(), "{:?}", check(&doc, level));
        let report = out.report.unwrap();
        assert_eq!(
            report["fonts_embedded"],
            serde_json::json!(["Helvetica", "Times-Bold"])
        );
        assert!(report["removed"]
            .as_array()
            .unwrap()
            .iter()
            .any(|r| r == "javascript"));
        // XMP non compressé, niveau et auteur synchronisés avec /Info.
        let cat = doc.catalog().unwrap();
        let meta = doc
            .get_object(cat.get(b"Metadata").unwrap().as_reference().unwrap())
            .unwrap()
            .as_stream()
            .unwrap();
        assert!(!meta.dict.has(b"Filter"));
        let xmp = String::from_utf8(meta.content.clone()).unwrap();
        let part = match level {
            Level::A1b => 1,
            Level::A2b => 2,
            Level::A3b => 3,
        };
        assert!(xmp.contains(&format!("<pdfaid:part>{part}</pdfaid:part>")));
        assert!(
            xmp.contains("<rdf:li>Équipe</rdf:li>") && xmp.contains("2024-01-31T10:15:00+01:00")
        );
        assert!(doc.trailer.get(b"ID").is_ok());
        assert_eq!(doc.version, if level == Level::A1b { "1.4" } else { "1.7" });
        let info = doc
            .get_dictionary(doc.trailer.get(b"Info").unwrap().as_reference().unwrap())
            .unwrap();
        assert!(info.get(b"Custom").is_err());
    }
}

#[cfg(feature = "pdfium")]
#[test]
fn text_survives_font_substitution() {
    if pdf_core::raster::init(None).is_err() {
        assert!(std::env::var_os("LABOITEPDF_REQUIRE_PDFIUM").is_none());
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let src = plain(dir.path(), false);
    let out = run(&src, Level::A2b, dir.path()).unwrap();
    let before = pdf_core::raster::page_texts(&InputFile::new(&src)).unwrap();
    let after = pdf_core::raster::page_texts(&InputFile::new(&out.path)).unwrap();
    assert_eq!(before, after);
    assert!(after[0].contains("Reçu le 3 mai € l'été"), "{after:?}");
    // Métriques compatibles : le rendu reste très proche.
    let (w, h, a) = pdf_core::raster::render_rgba(&InputFile::new(&src), 0, 400).unwrap();
    let (_, _, b) = pdf_core::raster::render_rgba(&InputFile::new(&out.path), 0, 400).unwrap();
    let differing = a
        .chunks(4)
        .zip(b.chunks(4))
        .filter(|(x, y)| x.iter().zip(y.iter()).any(|(p, q)| p.abs_diff(*q) > 96))
        .count();
    assert!(
        (differing as f64) / f64::from(w * h) < 0.01,
        "{differing} pixels différents"
    );
}

#[test]
fn transparency_blocks_level_1b_only() {
    let dir = tempfile::tempdir().unwrap();
    let src = plain(dir.path(), true);
    match run(&src, Level::A1b, dir.path()) {
        Err(Error::NotConformant(msg)) => assert!(msg.contains("transparence"), "{msg}"),
        other => panic!("{other:?}"),
    }
    assert!(run(&src, Level::A2b, dir.path()).is_ok());
}

#[test]
fn fixtures_convert_to_2b() {
    let dir = tempfile::tempdir().unwrap();
    for f in [
        "simple.pdf",
        "pages-10.pdf",
        "contract.pdf",
        "orientations.pdf",
    ] {
        let out = run(&fixture(f), Level::A2b, dir.path());
        assert!(out.is_ok(), "{f}: {out:?}");
    }
}
