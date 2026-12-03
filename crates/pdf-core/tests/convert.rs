#![allow(clippy::unwrap_used, clippy::expect_used)] // tests : un échec doit paniquer

use std::io::Write as _;
use std::path::{Path, PathBuf};

use lopdf::Object;
use pdf_core::document;
use pdf_core::progress::{CancelToken, NoProgress};
use pdf_core::tools::images_to_pdf::{ImagesToPdf, ImagesToPdfOptions, Orientation, PageSize};
use pdf_core::tools::office;
use pdf_core::{InputFile, Produced, RunContext, Tool};

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fixtures")
        .join(name)
}

fn run<T: Tool>(
    tool: &T,
    inputs: &[&Path],
    opts: &T::Options,
    scratch: &Path,
) -> pdf_core::Result<Vec<Produced>> {
    tool.validate(opts)?;
    let ctx = RunContext {
        progress: &NoProgress,
        cancel: &CancelToken::new(),
        scratch,
    };
    let inputs: Vec<InputFile> = inputs.iter().map(|p| InputFile::new(*p)).collect();
    tool.run(&inputs, opts, &ctx)
}

fn media_box(p: &Produced, page: u32) -> Vec<f32> {
    let doc = document::open(&InputFile::new(&p.path)).unwrap().doc;
    let id = doc.get_pages()[&page];
    doc.get_dictionary(id)
        .unwrap()
        .get(b"MediaBox")
        .unwrap()
        .as_array()
        .unwrap()
        .iter()
        .map(|o| o.as_float().unwrap())
        .collect()
}

#[test]
fn images_to_pdf_layouts() {
    let dir = tempfile::tempdir().unwrap();
    let wide = dir.path().join("large.png");
    image::RgbaImage::from_fn(800, 400, |x, _| {
        image::Rgba([(x % 255) as u8, 90, 160, if x < 400 { 255 } else { 128 }])
    })
    .save(&wide)
    .unwrap();
    let tall = dir.path().join("photo.jpg");
    image::RgbImage::from_fn(300, 600, |_, y| image::Rgb([(y % 255) as u8, 120, 40]))
        .save(&tall)
        .unwrap();

    // Un seul PDF, A4, orientation automatique.
    let out = run(
        &ImagesToPdf,
        &[&wide, &tall],
        &ImagesToPdfOptions::default(),
        dir.path(),
    )
    .unwrap();
    assert_eq!(out.len(), 1);
    assert_eq!(out[0].file_name, "large.pdf");
    let mb1 = media_box(&out[0], 1);
    let mb2 = media_box(&out[0], 2);
    assert!(mb1[2] > mb1[3], "image large → paysage : {mb1:?}");
    assert!(mb2[3] > mb2[2], "image haute → portrait : {mb2:?}");

    // Le JPEG est intégré sans recodage ; le PNG transparent a un masque.
    let doc = document::open(&InputFile::new(&out[0].path)).unwrap().doc;
    let jpeg = std::fs::read(&tall).unwrap();
    let images: Vec<&lopdf::Stream> = doc
        .objects
        .values()
        .filter_map(|o| o.as_stream().ok())
        .filter(|s| s.dict.get(b"Subtype").and_then(Object::as_name).ok() == Some(b"Image"))
        .collect();
    assert!(images.iter().any(|s| s.content == jpeg), "JPEG recodé");
    assert!(
        images.iter().any(|s| s.dict.get(b"SMask").is_ok()),
        "masque alpha absent"
    );

    // Un PDF par image, page ajustée, sans marge.
    let opts = ImagesToPdfOptions {
        page_size: PageSize::Fit,
        orientation: Orientation::Auto,
        margin: 0.0,
        single: false,
    };
    let out = run(&ImagesToPdf, &[&wide, &tall], &opts, dir.path()).unwrap();
    assert_eq!(out.len(), 2);
    assert_eq!(media_box(&out[0], 1), vec![0.0, 0.0, 600.0, 300.0]);

    let junk = dir.path().join("faux.png");
    std::fs::write(&junk, b"pas une image").unwrap();
    assert!(run(
        &ImagesToPdf,
        &[&junk],
        &ImagesToPdfOptions::default(),
        dir.path()
    )
    .is_err());
}

/// DOCX minimal (Word 2007+), écrit à la main.
fn minimal_docx(path: &Path, text: &str) {
    let file = std::fs::File::create(path).unwrap();
    let mut z = zip::ZipWriter::new(file);
    let o = zip::write::SimpleFileOptions::default();
    let parts = [
        ("[Content_Types].xml", r#"<?xml version="1.0" encoding="UTF-8"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/></Types>"#.to_owned()),
        ("_rels/.rels", r#"<?xml version="1.0" encoding="UTF-8"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>"#.to_owned()),
        ("word/document.xml", format!(r#"<?xml version="1.0" encoding="UTF-8"?><w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body><w:p><w:r><w:t>{text}</w:t></w:r></w:p></w:body></w:document>"#)),
    ];
    for (name, body) in parts {
        z.start_file(name, o).unwrap();
        z.write_all(body.as_bytes()).unwrap();
    }
    z.finish().unwrap();
}

fn soffice_available() -> bool {
    if pdf_core::sidecar::LIBREOFFICE.locate().is_ok() {
        return true;
    }
    assert!(
        std::env::var("LABOITEPDF_REQUIRE_SOFFICE").as_deref() != Ok("1"),
        "LibreOffice requis"
    );
    eprintln!("LibreOffice absent : test ignoré");
    false
}

#[cfg(feature = "pdfium")]
#[test]
fn office_documents_convert() {
    if !soffice_available() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let docx = dir.path().join("lettre.docx");
    minimal_docx(&docx, "Bonjour depuis Word");
    let fods = dir.path().join("budget.fods");
    std::fs::write(&fods, r#"<?xml version="1.0" encoding="UTF-8"?><office:document xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:table="urn:oasis:names:tc:opendocument:xmlns:table:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" office:version="1.2" office:mimetype="application/vnd.oasis.opendocument.spreadsheet"><office:body><office:spreadsheet><table:table table:name="Feuille1"><table:table-row><table:table-cell><text:p>Total tableur</text:p></table:table-cell></table:table-row></table:table></office:spreadsheet></office:body></office:document>"#).unwrap();
    let fodp = dir.path().join("slides.fodp");
    std::fs::write(&fodp, r#"<?xml version="1.0" encoding="UTF-8"?><office:document xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:draw="urn:oasis:names:tc:opendocument:xmlns:drawing:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" xmlns:svg="urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0" office:version="1.2" office:mimetype="application/vnd.oasis.opendocument.presentation"><office:body><office:presentation><draw:page draw:name="p1"><draw:frame svg:x="2cm" svg:y="2cm" svg:width="20cm" svg:height="3cm"><draw:text-box><text:p>Diapo de test</text:p></draw:text-box></draw:frame></draw:page></office:presentation></office:body></office:document>"#).unwrap();

    for (tool, path, needle) in [
        (office::WORD, &docx, "Bonjour depuis Word"),
        (office::EXCEL, &fods, "Total tableur"),
        (office::POWERPOINT, &fodp, "Diapo de test"),
    ] {
        let out = run(&tool, &[path], &Default::default(), dir.path())
            .unwrap_or_else(|e| panic!("{}: {e}", tool.id));
        let texts = pdf_core::raster::page_texts(&InputFile::new(&out[0].path)).unwrap();
        assert!(texts.concat().contains(needle), "{}: {texts:?}", tool.id);
    }
}

#[cfg(feature = "pdfium")]
mod ocr {
    use super::*;
    use pdf_core::raster;
    use pdf_core::tools::ocr::{Ocr, OcrOptions};

    fn available() -> bool {
        let ok = pdf_core::sidecar::TESSERACT.locate().is_ok() && raster::init(None).is_ok();
        if !ok {
            assert!(
                std::env::var("LABOITEPDF_REQUIRE_TESSERACT").as_deref() != Ok("1"),
                "Tesseract requis"
            );
            eprintln!("Tesseract absent : test ignoré");
        }
        ok
    }

    #[test]
    fn scanned_pdf_becomes_searchable() {
        if !available() {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        // « Scan » : la page 2 de simple.pdf rastérisée puis remise en PDF.
        let png = raster::render_png(&InputFile::new(fixture("simple.pdf")), 1, 1240).unwrap();
        let img = dir.path().join("scan.png");
        std::fs::write(&img, png).unwrap();
        let opts = ImagesToPdfOptions {
            page_size: PageSize::A4,
            margin: 0.0,
            ..Default::default()
        };
        let scanned = run(&ImagesToPdf, &[&img], &opts, dir.path()).unwrap();
        assert!(
            raster::page_texts(&InputFile::new(&scanned[0].path)).unwrap()[0]
                .trim()
                .is_empty()
        );

        let opts = OcrOptions {
            languages: vec!["eng".into()],
            export_text: true,
            ..Default::default()
        };
        let out = run(&Ocr, &[&scanned[0].path], &opts, dir.path()).unwrap();
        assert_eq!(out.len(), 2, "PDF + texte");
        let text = raster::page_texts(&InputFile::new(&out[0].path)).unwrap();
        assert!(text[0].contains("Page 2"), "{text:?}");
        assert!(std::fs::read_to_string(&out[1].path)
            .unwrap()
            .contains("Page 2"));

        // Déjà indexable : aucune page retraitée.
        let again = run(
            &Ocr,
            &[&out[0].path],
            &OcrOptions {
                languages: vec!["eng".into()],
                ..Default::default()
            },
            dir.path(),
        )
        .unwrap();
        assert!(again[0].warnings.contains(&"already_searchable".to_owned()));
    }
}

/// Un outil PDF qui accepte aussi les images les met d'abord en page : la
/// sortie garde le nom de l'image, et une image se fusionne avec un PDF.
#[test]
fn pdf_tools_accept_images() {
    let dir = tempfile::tempdir().unwrap();
    let photo = dir.path().join("facture.png");
    image::RgbImage::from_fn(400, 600, |x, _| image::Rgb([(x % 255) as u8, 200, 200]))
        .save(&photo)
        .unwrap();
    let ctx = RunContext {
        progress: &NoProgress,
        cancel: &CancelToken::new(),
        scratch: dir.path(),
    };

    let rotate = pdf_core::tools::find("rotate").unwrap();
    let out = rotate
        .run_json(&[InputFile::new(&photo)], &serde_json::Value::Null, &ctx)
        .unwrap();
    assert_eq!(out[0].file_name, "facture.pdf");
    let doc = document::open(&InputFile::new(&out[0].path)).unwrap().doc;
    assert_eq!(doc.get_pages().len(), 1);

    let merge = pdf_core::tools::find("merge").unwrap();
    let out = merge
        .run_json(
            &[
                InputFile::new(fixture("simple.pdf")),
                InputFile::new(&photo),
            ],
            &serde_json::Value::Null,
            &ctx,
        )
        .unwrap();
    let pages = document::open(&InputFile::new(&out[0].path))
        .unwrap()
        .doc
        .get_pages()
        .len();
    let simple = document::open(&InputFile::new(fixture("simple.pdf")))
        .unwrap()
        .doc
        .get_pages()
        .len();
    assert_eq!(pages, simple + 1);

    // Un outil réservé aux PDF n'accepte toujours pas d'image.
    let split = pdf_core::tools::find("split").unwrap();
    assert!(split
        .run_json(&[InputFile::new(&photo)], &serde_json::Value::Null, &ctx)
        .is_err());
}
