#![allow(clippy::unwrap_used, clippy::expect_used)] // tests : un échec doit paniquer
#![cfg(feature = "pdfium")]

use std::path::{Path, PathBuf};

use pdf_core::pages::PageSelection;
use pdf_core::progress::{CancelToken, NoProgress};
use pdf_core::raster;
use pdf_core::tools::images_to_pdf::{ImagesToPdf, ImagesToPdfOptions};
use pdf_core::tools::merge::{Merge, MergeOptions};
use pdf_core::tools::pdf_to_images::{ImageFormat, Mode, PdfToImages, PdfToImagesOptions};
use pdf_core::{InputFile, Produced, RunContext, Tool};

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fixtures")
        .join(name)
}

fn pdfium() -> bool {
    match raster::init(None) {
        Ok(_) => true,
        Err(e) if std::env::var_os("LABOITEPDF_REQUIRE_PDFIUM").is_some() => panic!("{e}"),
        Err(_) => false,
    }
}

fn run<T: Tool>(tool: &T, inputs: &[&Path], o: &T::Options, dir: &Path) -> Vec<Produced> {
    tool.validate(o).unwrap();
    let ctx = RunContext {
        progress: &NoProgress,
        cancel: &CancelToken::new(),
        scratch: dir,
    };
    let inputs: Vec<InputFile> = inputs.iter().map(InputFile::new).collect();
    tool.run(&inputs, o, &ctx).unwrap()
}

#[test]
fn pages_are_rendered_at_the_requested_resolution() {
    if !pdfium() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let o = PdfToImagesOptions {
        dpi: 72,
        pages: PageSelection::Ranges("2-3".into()),
        ..Default::default()
    };
    let out = run(&PdfToImages, &[&fixture("pages-10.pdf")], &o, dir.path());
    assert_eq!(
        out.iter().map(|p| p.file_name.as_str()).collect::<Vec<_>>(),
        ["pages-10_page02.png", "pages-10_page03.png"]
    );
    let img = image::open(&out[0].path).unwrap();
    let doc = pdf_core::document::open(&InputFile::new(fixture("pages-10.pdf")))
        .unwrap()
        .doc;
    let (w, _) = pdf_core::document::page_display_size(&doc, doc.get_pages()[&2]).unwrap();
    assert!(
        (img.width() as f32 - w).abs() <= 1.0,
        "{} vs {w}",
        img.width()
    );

    let jpg = run(
        &PdfToImages,
        &[&fixture("simple.pdf")],
        &PdfToImagesOptions {
            format: ImageFormat::Jpg,
            dpi: 100,
            ..Default::default()
        },
        dir.path(),
    );
    assert!(jpg[0].file_name.ends_with(".jpg"));
    assert_eq!(&std::fs::read(&jpg[0].path).unwrap()[..2], &[0xFF, 0xD8]);
    assert!(PdfToImages
        .validate(&PdfToImagesOptions {
            dpi: 5000,
            ..Default::default()
        })
        .is_err());
}

#[test]
fn embedded_images_are_extracted_once() {
    if !pdfium() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let png = dir.path().join("logo.png");
    image::RgbImage::from_fn(40, 30, |x, _| image::Rgb([(x * 6) as u8, 80, 200]))
        .save(&png)
        .unwrap();
    let one = run(
        &ImagesToPdf,
        &[&png],
        &ImagesToPdfOptions::default(),
        dir.path(),
    );
    // Même image sur deux pages : extraite une seule fois.
    let two = run(
        &Merge,
        &[&one[0].path, &one[0].path],
        &MergeOptions::default(),
        dir.path(),
    );
    let out = run(
        &PdfToImages,
        &[&two[0].path],
        &PdfToImagesOptions {
            mode: Mode::Extract,
            ..Default::default()
        },
        dir.path(),
    );
    assert_eq!(out.len(), 1, "{out:?}");
    let img = image::open(&out[0].path).unwrap();
    assert_eq!((img.width(), img.height()), (40, 30));

    // Aucun image : erreur claire.
    let ctx = RunContext {
        progress: &NoProgress,
        cancel: &CancelToken::new(),
        scratch: dir.path(),
    };
    assert!(PdfToImages
        .run(
            &[InputFile::new(fixture("simple.pdf"))],
            &PdfToImagesOptions {
                mode: Mode::Extract,
                ..Default::default()
            },
            &ctx
        )
        .is_err());
}
