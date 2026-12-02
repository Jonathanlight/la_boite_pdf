//! Tests qui exigent PDFium (`scripts/fetch-pdfium.sh`). Avec
//! `LABOITEPDF_REQUIRE_PDFIUM=1` (en CI), l'absence de PDFium fait échouer
//! les tests au lieu de les ignorer.
#![allow(clippy::unwrap_used, clippy::expect_used)] // tests : un échec doit paniquer
#![cfg(feature = "pdfium")]

use std::path::{Path, PathBuf};

use pdf_core::progress::{CancelToken, NoProgress};
use pdf_core::raster;
use pdf_core::secret::Password;
use pdf_core::tools::rotate;
use pdf_core::{InputFile, RunContext, Tool};

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fixtures")
        .join(name)
}

fn pdfium_available() -> bool {
    match raster::init(None) {
        Ok(_) => true,
        Err(e) if std::env::var_os("LABOITEPDF_REQUIRE_PDFIUM").is_some() => {
            panic!("PDFium requis : {e}")
        }
        Err(e) => {
            eprintln!("test ignoré : {e}");
            false
        }
    }
}

#[test]
fn pdfium_reads_fixtures_and_text() {
    if !pdfium_available() {
        return;
    }
    let texts = raster::page_texts(&InputFile::new(fixture("simple.pdf"))).unwrap();
    assert_eq!(texts.len(), 3);
    assert!(texts[1].contains("Page 2"));

    let enc = InputFile::new(fixture("encrypted-aes256.pdf"));
    assert!(raster::page_count(&enc).is_err());
    let enc = enc.with_password(Password::new("secret"));
    assert_eq!(raster::page_count(&enc).unwrap(), 2);
}

/// Non-régression visuelle : une rotation de 4 × 90° doit redonner une
/// page identique au pixel près.
#[test]
fn rotate_full_turn_is_pixel_identical() {
    if !pdfium_available() {
        return;
    }
    let scratch = tempfile::tempdir().unwrap();
    let ctx = RunContext {
        progress: &NoProgress,
        cancel: &CancelToken::new(),
        scratch: scratch.path(),
    };
    let mut current = fixture("simple.pdf");
    for _ in 0..4 {
        let out = rotate::Rotate
            .run(&[InputFile::new(&current)], &Default::default(), &ctx)
            .unwrap();
        current = out[0].path.clone();
    }
    let before = raster::render_rgba(&InputFile::new(fixture("simple.pdf")), 0, 300).unwrap();
    let after = raster::render_rgba(&InputFile::new(&current), 0, 300).unwrap();
    assert_eq!((before.0, before.1), (after.0, after.1));
    assert!(before.2 == after.2, "les rendus diffèrent");

    let png = raster::render_png(&InputFile::new(&current), 0, 120).unwrap();
    assert!(png.starts_with(b"\x89PNG"));
}
