#![allow(clippy::unwrap_used, clippy::expect_used)] // tests : un échec doit paniquer
#![cfg(feature = "pdfium")]

use std::io::Read as _;
use std::path::{Path, PathBuf};

use pdf_core::progress::{CancelToken, NoProgress};
use pdf_core::tools::from_pdf::{FromPdfOptions, EXCEL, MARKDOWN, POWERPOINT, WORD};
use pdf_core::tools::images_to_pdf::{ImagesToPdf, ImagesToPdfOptions};
use pdf_core::tools::office;
use pdf_core::{raster, InputFile, Produced, RunContext, Tool};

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

fn run<T: Tool>(tool: &T, input: &Path, o: &T::Options, dir: &Path) -> Produced {
    tool.validate(o).unwrap();
    let ctx = RunContext {
        progress: &NoProgress,
        cancel: &CancelToken::new(),
        scratch: dir,
    };
    tool.run(&[InputFile::new(input)], o, &ctx)
        .unwrap()
        .remove(0)
}

fn no_ocr() -> FromPdfOptions {
    FromPdfOptions {
        ocr: false,
        ..Default::default()
    }
}

/// Parties XML d'un paquet OOXML, toutes bien formées.
fn parts(path: &Path) -> Vec<(String, String)> {
    let mut z = zip::ZipArchive::new(std::fs::File::open(path).unwrap()).unwrap();
    let mut out = Vec::new();
    for i in 0..z.len() {
        let mut f = z.by_index(i).unwrap();
        let name = f.name().unwrap().into_owned();
        if name.ends_with(".xml") || name.ends_with(".rels") {
            let mut s = String::new();
            f.read_to_string(&mut s).unwrap();
            roxmltree::Document::parse(&s).unwrap_or_else(|e| panic!("{name}: {e}"));
            out.push((name, s));
        }
    }
    out
}

fn part<'a>(parts: &'a [(String, String)], name: &str) -> &'a str {
    &parts
        .iter()
        .find(|(n, _)| n == name)
        .unwrap_or_else(|| panic!("{name} absent"))
        .1
}

#[test]
fn markdown_word_powerpoint_excel() {
    if !pdfium() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let src = fixture("layout-report.pdf");

    let md = run(&MARKDOWN, &src, &no_ocr(), dir.path());
    assert_eq!(md.file_name, "layout-report.md");
    let text = std::fs::read_to_string(&md.path).unwrap();
    assert!(
        text.contains("| Nord | 1 200 | 1 350 | +12,5 % |"),
        "{text}"
    );

    let docx = run(&WORD, &src, &no_ocr(), dir.path());
    let p = parts(&docx.path);
    let doc = part(&p, "word/document.xml");
    assert!(doc.contains("<w:pStyle w:val=\"Heading1\"/>") && doc.contains("Rapport trimestriel"));
    assert!(doc.contains("<w:numId w:val=\"1\"/>"), "liste à puces");
    assert_eq!(doc.matches("<w:tr>").count(), 4, "tableau 4 lignes");
    assert!(doc.contains("<w:b/></w:rPr><w:t xml:space=\"preserve\">troisième trimestre</w:t>"));

    let pptx = run(
        &POWERPOINT,
        &fixture("layout-columns.pdf"),
        &no_ocr(),
        dir.path(),
    );
    let p = parts(&pptx.path);
    let slide = part(&p, "ppt/slides/slide1.xml");
    assert!(
        slide.contains("GAUCHE-DEBUT")
            && slide.contains("DROITE-FIN")
            && slide.contains("txBox=\"1\"")
    );
    assert!(part(&p, "ppt/presentation.xml").contains("<p:sldId id=\"256\""));

    let xlsx = run(&EXCEL, &src, &no_ocr(), dir.path());
    assert!(xlsx.warnings.is_empty(), "{:?}", xlsx.warnings);
    let p = parts(&xlsx.path);
    let sheet = part(&p, "xl/worksheets/sheet1.xml");
    assert!(
        sheet.contains("<v>1200</v>") && sheet.contains("<v>0.125</v>"),
        "{sheet}"
    );

    // Contrôle tiers : LibreOffice rouvre chaque fichier produit.
    if pdf_core::sidecar::LIBREOFFICE.locate().is_err() {
        assert!(
            std::env::var("LABOITEPDF_REQUIRE_SOFFICE").as_deref() != Ok("1"),
            "LibreOffice requis"
        );
        return;
    }
    for (tool, file, ext, needle) in [
        (office::WORD, &docx, "docx", "Tableau des ventes"),
        (office::POWERPOINT, &pptx, "pptx", "DROITE-FIN"),
        (office::EXCEL, &xlsx, "xlsx", "le-de-France"),
    ] {
        let copy = dir.path().join(format!("roundtrip.{ext}"));
        std::fs::copy(&file.path, &copy).unwrap();
        let pdf = run(&tool, &copy, &Default::default(), dir.path());
        let texts = raster::page_texts(&InputFile::new(&pdf.path))
            .unwrap()
            .concat();
        assert!(texts.contains(needle), "{ext}: {texts}");
    }
}

#[test]
fn scanned_pages_are_reported_or_recognized() {
    if !pdfium() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let png = raster::render_png(&InputFile::new(fixture("layout-report.pdf")), 0, 1700).unwrap();
    let img = dir.path().join("scan.png");
    std::fs::write(&img, png).unwrap();
    let scanned = run(
        &ImagesToPdf,
        &img,
        &ImagesToPdfOptions::default(),
        dir.path(),
    );
    let without = run(&MARKDOWN, &scanned.path, &no_ocr(), dir.path());
    assert!(without
        .warnings
        .contains(&"scanned_pages_without_ocr".to_owned()));
    let with = run(
        &MARKDOWN,
        &scanned.path,
        &FromPdfOptions {
            languages: vec!["eng".into()],
            ..Default::default()
        },
        dir.path(),
    );
    if with.warnings.contains(&"ocr_applied".to_owned()) {
        let text = std::fs::read_to_string(&with.path).unwrap_or_default();
        let zip_text = if with.file_name.ends_with(".zip") {
            "zip".to_owned()
        } else {
            text
        };
        assert!(
            zip_text == "zip" || zip_text.contains("Rapport"),
            "{zip_text}"
        );
    } else {
        assert!(
            std::env::var("LABOITEPDF_REQUIRE_TESSERACT").as_deref() != Ok("1"),
            "Tesseract requis"
        );
    }
}
