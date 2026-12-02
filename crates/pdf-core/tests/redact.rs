#![allow(clippy::unwrap_used, clippy::expect_used)] // tests : un échec doit paniquer
#![cfg(feature = "pdfium")]

use std::path::{Path, PathBuf};

use lopdf::content::{Content, Operation};
use lopdf::{dictionary, Document, Object, Stream};
use pdf_core::progress::{CancelToken, NoProgress};
use pdf_core::raster;
use pdf_core::tools::redact::{find, Pattern, Redact, RedactOptions, Zone};
use pdf_core::{InputFile, RunContext, Tool};

fn pdfium() -> bool {
    match raster::init(None) {
        Ok(_) => true,
        Err(e) if std::env::var_os("LABOITEPDF_REQUIRE_PDFIUM").is_some() => panic!("{e}"),
        Err(_) => false,
    }
}

/// Deux pages : la première contient des données personnelles.
fn sample(dir: &Path) -> PathBuf {
    let mut doc = Document::with_version("1.7");
    let pages_id = doc.new_object_id();
    let font = doc.add_object(dictionary! { "Type" => "Font", "Subtype" => "Type1", "BaseFont" => "Helvetica", "Encoding" => "WinAnsiEncoding" });
    let line = |y: i64, s: &str| {
        vec![
            Operation::new("BT", vec![]),
            Operation::new("Tf", vec!["F1".into(), 14.into()]),
            Operation::new("Td", vec![60.into(), y.into()]),
            Operation::new("Tj", vec![Object::string_literal(s)]),
            Operation::new("ET", vec![]),
        ]
    };
    let mut p1 = Vec::new();
    p1.extend(line(760, "Contact : jean.dupont@example.com"));
    p1.extend(line(730, "Telephone : 06 12 34 56 78"));
    p1.extend(line(700, "IBAN : FR76 3000 6000 0112 3456 7890 189"));
    p1.extend(line(670, "Texte conserve sans donnee"));
    let mut kids = vec![];
    for ops in [p1, line(760, "Seconde page intacte")] {
        let c = doc.add_object(Stream::new(
            dictionary! {},
            Content { operations: ops }.encode().unwrap(),
        ));
        let p = doc.add_object(dictionary! { "Type" => "Page", "Parent" => pages_id, "MediaBox" => vec![0.into(), 0.into(), 595.into(), 842.into()], "Contents" => c });
        kids.push(p.into());
    }
    doc.objects.insert(pages_id, Object::Dictionary(dictionary! { "Type" => "Pages", "Kids" => kids, "Count" => 2, "Resources" => dictionary! { "Font" => dictionary! { "F1" => font } } }));
    // Pièce jointe : elle aussi porte des données personnelles.
    let file = doc.add_object(Stream::new(
        dictionary! { "Type" => "EmbeddedFile" },
        b"Jean Dupont, piece jointe".to_vec(),
    ));
    let spec = doc.add_object(dictionary! { "Type" => "Filespec", "F" => Object::string_literal("cv.txt"), "EF" => dictionary! { "F" => file } });
    let names = dictionary! { "EmbeddedFiles" => dictionary! { "Names" => vec![Object::string_literal("cv.txt"), spec.into()] } };
    let cat =
        doc.add_object(dictionary! { "Type" => "Catalog", "Pages" => pages_id, "Names" => names });
    doc.trailer.set("Root", cat);
    let info = doc.add_object(dictionary! { "Author" => Object::string_literal("Jean Dupont") });
    doc.trailer.set("Info", info);
    let path = dir.join("donnees.pdf");
    doc.save(&path).unwrap();
    path
}

/// Le texte apparaît-il quelque part dans le fichier, y compris dans un
/// flux compressé ?
fn file_contains(path: &Path, needle: &[u8]) -> bool {
    let raw = std::fs::read(path).unwrap();
    if raw.windows(needle.len()).any(|w| w == needle) {
        return true;
    }
    let doc = Document::load(path).unwrap();
    doc.objects.values().any(|o| match o {
        Object::Stream(s) => s
            .decompressed_content()
            .unwrap_or_else(|_| s.content.clone())
            .windows(needle.len())
            .any(|w| w == needle),
        _ => false,
    })
}

#[test]
fn presets_find_personal_data() {
    if !pdfium() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let input = InputFile::new(sample(dir.path()));
    for (p, expected) in [
        (Pattern::Email, "jean.dupont@example.com"),
        (Pattern::Phone, "06 12 34 56 78"),
        (Pattern::Iban, "FR76 3000 6000 0112 3456 7890 189"),
    ] {
        let m = find(&input, std::slice::from_ref(&p)).unwrap();
        assert_eq!(m.len(), 1, "{p:?}: {m:?}");
        assert_eq!(m[0].text, expected);
        assert_eq!(m[0].page, 1);
    }
    let m = find(
        &input,
        &[Pattern::Text {
            value: "seconde PAGE".into(),
            ignore_case: true,
        }],
    )
    .unwrap();
    assert_eq!(m[0].page, 2);
}

#[test]
fn redacted_text_is_gone_from_the_file() {
    if !pdfium() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let src = sample(dir.path());
    let opts = RedactOptions {
        patterns: vec![Pattern::Email, Pattern::Iban],
        ..Default::default()
    };
    Redact.validate(&opts).unwrap();
    let ctx = RunContext {
        progress: &NoProgress,
        cancel: &CancelToken::new(),
        scratch: dir.path(),
    };
    let out = Redact.run(&[InputFile::new(&src)], &opts, &ctx).unwrap();
    let path = &out[0].path;

    // Plus extractible, et absent du fichier lui-même.
    let texts = raster::page_texts(&InputFile::new(path)).unwrap();
    assert!(
        !texts[0].contains("dupont") && !texts[0].contains("FR76"),
        "{:?}",
        texts[0]
    );
    assert!(!file_contains(path, b"dupont"));
    assert!(!file_contains(path, b"3000 6000"));
    // Le reste de la page reste lisible et cherchable.
    assert!(texts[0].contains("Texte conserve"), "{:?}", texts[0]);
    assert!(texts[0].contains("06 12 34 56 78"));
    // Métadonnées et pièces jointes nettoyées (elles portaient le nom).
    assert!(!file_contains(path, b"Jean Dupont"));

    // Pixels noirs sous la zone de l'e-mail.
    let zone = find(&InputFile::new(&src), &[Pattern::Email]).unwrap()[0].zones[0];
    let (w, h, px) = raster::render_rgba(&InputFile::new(path), 0, 600).unwrap();
    let (cx, cy) = (
        ((zone.x + zone.width / 2.0) * f64::from(w)) as u32,
        ((zone.y + zone.height / 2.0) * f64::from(h)) as u32,
    );
    let i = ((cy * w + cx) * 4) as usize;
    assert!(
        px[i] < 20 && px[i + 1] < 20 && px[i + 2] < 20,
        "{:?}",
        &px[i..i + 3]
    );
}

#[test]
fn untouched_pages_keep_their_content() {
    if !pdfium() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let src = sample(dir.path());
    let opts = RedactOptions {
        zones: vec![Zone {
            page: 1,
            x: 0.1,
            y: 0.08,
            width: 0.5,
            height: 0.03,
        }],
        clean_metadata: false,
        ..Default::default()
    };
    let ctx = RunContext {
        progress: &NoProgress,
        cancel: &CancelToken::new(),
        scratch: dir.path(),
    };
    let out = Redact.run(&[InputFile::new(&src)], &opts, &ctx).unwrap();
    let before = Document::load(&src).unwrap();
    let after = Document::load(&out[0].path).unwrap();
    let content = |d: &Document, n: u32| d.get_page_content(d.get_pages()[&n]);
    assert_eq!(content(&before, 2), content(&after, 2));
    assert_ne!(content(&before, 1), content(&after, 1));
    assert!(Redact.validate(&RedactOptions::default()).is_err());
}
