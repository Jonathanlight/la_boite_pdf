#![allow(clippy::unwrap_used, clippy::expect_used)] // tests : un échec doit paniquer

use std::path::{Path, PathBuf};

use pdf_core::progress::{CancelToken, NoProgress};
use pdf_core::tools::sign::{Align, Content, Edit, Family, PageTarget, Placement, SignOptions};
use pdf_core::{InputFile, Produced, RunContext, Tool};

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fixtures")
        .join(name)
}

fn place(y: f64, width: f64, height: f64, content: Content) -> Placement {
    Placement {
        pages: PageTarget::Page { page: 1 },
        x: 0.1,
        y,
        width,
        height,
        rotation: 0.0,
        content,
        opacity: None,
        multiply: false,
    }
}

fn run(placements: Vec<Placement>, dir: &Path) -> Produced {
    let opts = SignOptions {
        placements,
        incremental: false,
    };
    Edit.validate(&opts).unwrap();
    let ctx = RunContext {
        progress: &NoProgress,
        cancel: &CancelToken::new(),
        scratch: dir,
    };
    Edit.run(&[InputFile::new(fixture("simple.pdf"))], &opts, &ctx)
        .unwrap()
        .remove(0)
}

fn png(dir: &Path) -> PathBuf {
    let path = dir.join("rouge.png");
    image::RgbImage::from_pixel(8, 8, image::Rgb([220, 0, 0]))
        .save(&path)
        .unwrap();
    path
}

#[test]
fn layers_are_written_into_the_page() {
    let dir = tempfile::tempdir().unwrap();
    let text = Content::TextBox {
        text: "Première ligne assez longue pour être coupée\nDeuxième".into(),
        family: Family::Times,
        bold: true,
        italic: false,
        size: 14.0,
        color: "#112233".into(),
        align: Align::Center,
    };
    let shape = Content::Svg { svg: r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10"><rect width="10" height="10" fill="#00ff00" stroke="#0000ff"/></svg>"##.into(), color: "#000000".into(), keep_colors: true };
    let mut highlight = place(0.5, 200.0, 20.0, Content::Svg { svg: r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1 1"><rect width="1" height="1"/></svg>"#.into(), color: "#FFE600".into(), keep_colors: false });
    highlight.multiply = true;
    highlight.opacity = Some(0.5);
    let out = run(
        vec![
            place(0.2, 150.0, 80.0, text),
            place(0.35, 40.0, 40.0, shape),
            place(
                0.45,
                30.0,
                30.0,
                Content::Image {
                    path: png(dir.path()),
                },
            ),
            highlight,
        ],
        dir.path(),
    );
    assert!(out.file_name.ends_with("_modifie.pdf") || out.file_name.ends_with(".pdf"));
    let doc = lopdf::Document::load(&out.path).unwrap();
    let mut all = Vec::new();
    for o in doc.objects.values() {
        if let lopdf::Object::Stream(s) = o {
            all.extend(format!("{:?}", s.dict).into_bytes());
            all.extend(
                s.decompressed_content()
                    .unwrap_or_else(|_| s.content.clone()),
            );
            all.push(b'\n');
        }
        if let Ok(d) = o.as_dict() {
            all.extend(format!("{d:?}").into_bytes());
        }
    }
    let all = String::from_utf8_lossy(&all);
    assert!(all.contains("Times-Bold"), "police");
    assert!(all.contains("Deuxi"), "seconde ligne");
    assert!(
        all.contains("0 1 0 rg") && all.contains("0 0 1 RG"),
        "couleurs gardées"
    );
    assert!(all.contains("Multiply"), "mode produit");
    assert!(all.contains("Image"), "image");

    #[cfg(feature = "pdfium")]
    if pdf_core::raster::init(None).is_ok() {
        let texts = pdf_core::raster::page_texts(&InputFile::new(&out.path)).unwrap();
        assert!(
            texts[0].contains("Première ligne") && texts[0].contains("Deuxième"),
            "{:?}",
            texts[0]
        );
    }
}

#[test]
fn bad_layers_are_rejected() {
    let mut p = place(
        0.2,
        100.0,
        20.0,
        Content::Image {
            path: PathBuf::from("/inexistant.png"),
        },
    );
    assert!(Edit
        .validate(&SignOptions {
            placements: vec![p.clone()],
            incremental: false
        })
        .is_err());
    p.content = Content::TextBox {
        text: "x".into(),
        family: Family::Helvetica,
        bold: false,
        italic: false,
        size: 1000.0,
        color: "#000000".into(),
        align: Align::Left,
    };
    assert!(Edit
        .validate(&SignOptions {
            placements: vec![p.clone()],
            incremental: false
        })
        .is_err());
    p.content = Content::Text {
        text: "x".into(),
        color: "#000000".into(),
    };
    p.opacity = Some(2.0);
    assert!(Edit
        .validate(&SignOptions {
            placements: vec![p],
            incremental: false
        })
        .is_err());
}
