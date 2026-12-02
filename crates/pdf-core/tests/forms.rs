#![allow(clippy::unwrap_used, clippy::expect_used)] // tests : un échec doit paniquer

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use pdf_core::document;
use pdf_core::forms::{list_fields, FieldKind, FieldValue, NewField};
use pdf_core::progress::{CancelToken, NoProgress};
use pdf_core::tools::forms::{Forms, FormsOptions};
use pdf_core::{InputFile, Produced, RunContext, Tool};

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fixtures")
        .join(name)
}

fn run(input: &Path, opts: &FormsOptions, dir: &Path) -> Produced {
    Forms.validate(opts).unwrap();
    let ctx = RunContext {
        progress: &NoProgress,
        cancel: &CancelToken::new(),
        scratch: dir,
    };
    Forms
        .run(&[InputFile::new(input)], opts, &ctx)
        .unwrap()
        .remove(0)
}

fn field(kind: FieldKind, name: &str, y: f64, options: &[&str]) -> NewField {
    NewField {
        kind,
        name: name.into(),
        page: 1,
        x: 0.1,
        y,
        width: if matches!(kind, FieldKind::Checkbox | FieldKind::Radio) {
            0.03
        } else {
            0.4
        },
        height: 0.025,
        options: options.iter().map(|s| (*s).to_owned()).collect(),
        date: false,
    }
}

fn created(dir: &Path) -> Produced {
    let opts = FormsOptions {
        create: vec![
            field(FieldKind::Text, "nom", 0.2, &[]),
            field(FieldKind::Checkbox, "accord", 0.3, &[]),
            field(FieldKind::Radio, "civilite", 0.4, &["Madame"]),
            field(FieldKind::Radio, "civilite", 0.45, &["Monsieur"]),
            field(FieldKind::Combo, "ville", 0.5, &["Lyon", "Paris"]),
            field(FieldKind::Signature, "signature", 0.6, &[]),
        ],
        ..Default::default()
    };
    run(&fixture("simple.pdf"), &opts, dir)
}

#[test]
fn created_fields_are_listed_with_their_kind() {
    let dir = tempfile::tempdir().unwrap();
    let out = created(dir.path());
    let doc = document::open(&InputFile::new(&out.path)).unwrap().doc;
    let fields = list_fields(&doc);
    let kinds: Vec<(String, FieldKind)> = fields.iter().map(|f| (f.name.clone(), f.kind)).collect();
    assert!(kinds.contains(&("nom".into(), FieldKind::Text)));
    assert!(kinds.contains(&("accord".into(), FieldKind::Checkbox)));
    assert_eq!(
        kinds
            .iter()
            .filter(|(n, k)| n == "civilite" && *k == FieldKind::Radio)
            .count(),
        2
    );
    assert!(kinds.contains(&("ville".into(), FieldKind::Combo)));
    assert!(kinds.contains(&("signature".into(), FieldKind::Signature)));
    let nom = fields.iter().find(|f| f.name == "nom").unwrap();
    assert!(
        (nom.x - 0.1).abs() < 1e-3 && (nom.y - 0.2).abs() < 1e-3,
        "{nom:?}"
    );
    let ville = fields.iter().find(|f| f.name == "ville").unwrap();
    assert_eq!(ville.options, vec!["Lyon", "Paris"]);
}

#[test]
fn fill_then_flatten() {
    let dir = tempfile::tempdir().unwrap();
    let out = created(dir.path());
    let mut values = BTreeMap::new();
    values.insert("nom".to_owned(), FieldValue::Text("Jonathan Kablan".into()));
    values.insert("accord".to_owned(), FieldValue::Bool(true));
    values.insert("civilite".to_owned(), FieldValue::Text("Monsieur".into()));
    values.insert("ville".to_owned(), FieldValue::Text("Lyon".into()));
    let filled = run(
        &out.path,
        &FormsOptions {
            values: values.clone(),
            ..Default::default()
        },
        dir.path(),
    );
    let doc = document::open(&InputFile::new(&filled.path)).unwrap().doc;
    let fields = list_fields(&doc);
    assert_eq!(
        fields
            .iter()
            .find(|f| f.name == "nom")
            .unwrap()
            .value
            .as_deref(),
        Some("Jonathan Kablan")
    );
    assert_eq!(
        fields
            .iter()
            .find(|f| f.name == "accord")
            .unwrap()
            .value
            .as_deref(),
        Some("Yes")
    );
    assert_eq!(
        fields
            .iter()
            .find(|f| f.name == "civilite")
            .unwrap()
            .value
            .as_deref(),
        Some("Monsieur")
    );

    let flat = run(
        &filled.path,
        &FormsOptions {
            flatten: true,
            ..Default::default()
        },
        dir.path(),
    );
    let doc = document::open(&InputFile::new(&flat.path)).unwrap().doc;
    assert!(list_fields(&doc).is_empty(), "plus aucun champ");
    assert!(doc.catalog().unwrap().get(b"AcroForm").is_err());
    let content = String::from_utf8_lossy(&doc.get_page_content(doc.get_pages()[&1])).into_owned();
    assert!(
        content.contains("LbpFld"),
        "apparences dessinées dans la page"
    );

    #[cfg(feature = "pdfium")]
    if pdf_core::raster::init(None).is_ok() {
        let texts = pdf_core::raster::page_texts(&InputFile::new(&flat.path)).unwrap();
        assert!(
            texts[0].contains("Jonathan Kablan") && texts[0].contains("Lyon"),
            "{:?}",
            texts[0]
        );
    }
}

#[test]
fn unknown_field_is_reported() {
    let dir = tempfile::tempdir().unwrap();
    let mut values = BTreeMap::new();
    values.insert("inexistant".to_owned(), FieldValue::Text("x".into()));
    let out = run(
        &fixture("contract.pdf"),
        &FormsOptions {
            values,
            ..Default::default()
        },
        dir.path(),
    );
    assert_eq!(out.warnings, vec!["unknown_fields".to_owned()]);
    let doc = document::open(&InputFile::new(fixture("contract.pdf")))
        .unwrap()
        .doc;
    let sig = list_fields(&doc);
    assert_eq!(sig.len(), 1);
    assert_eq!(sig[0].kind, FieldKind::Signature);
}
