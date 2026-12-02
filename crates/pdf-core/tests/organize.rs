#![allow(clippy::unwrap_used, clippy::expect_used)] // tests : un échec doit paniquer

use std::path::{Path, PathBuf};

use lopdf::{Document, Object};
use pdf_core::document::{self, page_rotation};
use pdf_core::progress::{CancelToken, NoProgress};
use pdf_core::tools::crop::{Crop, CropArea, CropOptions};
use pdf_core::tools::merge::{Merge, MergeOptions};
use pdf_core::tools::organize::{OrgPage, Organize, OrganizeOptions};
use pdf_core::tools::page_numbers::{Anchor, PageNumberOptions, PageNumbers};
use pdf_core::tools::split::{Split, SplitMode, SplitOptions};
use pdf_core::{InputFile, Produced, RunContext, Tool};

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fixtures")
        .join(name)
}

fn run<T: Tool>(tool: &T, inputs: &[&str], opts: &T::Options, scratch: &Path) -> Vec<Produced> {
    tool.validate(opts).unwrap();
    let ctx = RunContext {
        progress: &NoProgress,
        cancel: &CancelToken::new(),
        scratch,
    };
    let inputs: Vec<InputFile> = inputs.iter().map(|n| InputFile::new(fixture(n))).collect();
    tool.run(&inputs, opts, &ctx).unwrap()
}

fn load(p: &Produced) -> Document {
    document::open(&InputFile::new(&p.path)).unwrap().doc
}

fn pages(p: &Produced) -> usize {
    load(p).get_pages().len()
}

fn qpdf_check(path: &Path) {
    match std::process::Command::new("qpdf")
        .arg("--check")
        .arg(path)
        .output()
    {
        Ok(out) => assert!(
            out.status.success(),
            "qpdf : {}",
            String::from_utf8_lossy(&out.stdout)
        ),
        Err(_) if std::env::var_os("LABOITEPDF_REQUIRE_QPDF").is_some() => panic!("qpdf requis"),
        Err(_) => {}
    }
}

/// Titres des signets de premier niveau.
fn outline_titles(doc: &Document) -> Vec<String> {
    let Ok(cat) = doc.catalog() else {
        return vec![];
    };
    let Ok(outlines) = cat.get(b"Outlines").and_then(Object::as_reference) else {
        return vec![];
    };
    let mut cur = doc
        .get_dictionary(outlines)
        .unwrap()
        .get(b"First")
        .and_then(Object::as_reference)
        .ok();
    let mut titles = vec![];
    while let Some(id) = cur {
        let d = doc.get_dictionary(id).unwrap();
        if let Ok(Object::String(b, _)) = d.get(b"Title") {
            titles.push(String::from_utf8_lossy(b).into_owned());
        }
        cur = d.get(b"Next").and_then(Object::as_reference).ok();
    }
    titles
}

#[test]
fn merge_keeps_order_rotation_bookmarks_and_forms() {
    let dir = tempfile::tempdir().unwrap();
    let opts = MergeOptions {
        bookmarks: true,
        rotations: vec![0, 90],
    };
    let out = run(
        &Merge,
        &["simple.pdf", "pages-10.pdf", "contract.pdf"],
        &opts,
        dir.path(),
    );
    assert_eq!(out.len(), 1);
    let doc = load(&out[0]);
    assert_eq!(doc.get_pages().len(), 3 + 10 + 1);
    let rot: Vec<i64> = doc
        .get_pages()
        .values()
        .map(|id| page_rotation(&doc, *id))
        .collect();
    assert_eq!(&rot[..4], &[0, 0, 0, 90]);
    assert_eq!(outline_titles(&doc), vec!["simple", "pages-10", "contract"]);
    assert!(!document::has_digital_signature(&doc));
    // Le champ de signature du contrat (repris en entier) est conservé.
    let acro = doc
        .catalog()
        .unwrap()
        .get(b"AcroForm")
        .unwrap()
        .as_dict()
        .unwrap();
    assert_eq!(acro.get(b"Fields").unwrap().as_array().unwrap().len(), 1);
    qpdf_check(&out[0].path);
}

#[test]
fn merge_needs_two_files() {
    let dir = tempfile::tempdir().unwrap();
    let ctx = RunContext {
        progress: &NoProgress,
        cancel: &CancelToken::new(),
        scratch: dir.path(),
    };
    assert!(Merge
        .run(
            &[InputFile::new(fixture("simple.pdf"))],
            &MergeOptions::default(),
            &ctx
        )
        .is_err());
}

#[test]
fn split_modes() {
    let dir = tempfile::tempdir().unwrap();
    let split =
        |mode: SplitMode, file: &str| run(&Split, &[file], &SplitOptions { mode }, dir.path());

    let r = split(
        SplitMode::Ranges {
            ranges: "1-2, 3".into(),
            merge: false,
        },
        "simple.pdf",
    );
    assert_eq!(r.iter().map(pages).collect::<Vec<_>>(), vec![2, 1]);
    assert_eq!(r[0].file_name, "simple_p1-2.pdf");

    let r = split(
        SplitMode::Ranges {
            ranges: "3, 1".into(),
            merge: true,
        },
        "simple.pdf",
    );
    assert_eq!(r.len(), 1);
    assert_eq!(pages(&r[0]), 2);

    let r = split(SplitMode::Every { n: 4 }, "pages-10.pdf");
    assert_eq!(r.iter().map(pages).collect::<Vec<_>>(), vec![4, 4, 2]);

    assert_eq!(
        pages(
            &split(
                SplitMode::Extract {
                    pages: "2, 5-7".into()
                },
                "pages-10.pdf"
            )[0]
        ),
        4
    );

    let single = split(SplitMode::Single, "pages-500.pdf");
    assert_eq!(single.len(), 500);
    // Élagage : une page extraite ne traîne pas les 499 autres.
    let biggest = single
        .iter()
        .map(|p| std::fs::metadata(&p.path).unwrap().len())
        .max()
        .unwrap();
    assert!(
        biggest < 4_000,
        "page extraite trop lourde : {biggest} octets"
    );
    qpdf_check(&single[499].path);

    let by_size = split(SplitMode::MaxSize { max_bytes: 30_000 }, "pages-500.pdf");
    assert!(by_size.len() > 2);
    assert_eq!(by_size.iter().map(pages).sum::<usize>(), 500);
}

#[test]
fn organize_reorders_duplicates_inserts_and_rotates() {
    let dir = tempfile::tempdir().unwrap();
    let opts = OrganizeOptions {
        pages: vec![
            OrgPage::Page {
                src: 0,
                page: 3,
                rotate: 0,
            },
            OrgPage::Page {
                src: 0,
                page: 1,
                rotate: 90,
            },
            OrgPage::Page {
                src: 0,
                page: 1,
                rotate: 0,
            },
            OrgPage::Blank {
                width: 595.0,
                height: 842.0,
            },
            OrgPage::Page {
                src: 1,
                page: 5,
                rotate: 0,
            },
        ],
    };
    let out = run(
        &Organize,
        &["simple.pdf", "pages-10.pdf"],
        &opts,
        dir.path(),
    );
    let doc = load(&out[0]);
    assert_eq!(doc.get_pages().len(), 5);
    let rot: Vec<i64> = doc
        .get_pages()
        .values()
        .map(|id| page_rotation(&doc, *id))
        .collect();
    assert_eq!(rot, vec![0, 90, 0, 0, 0]);
    qpdf_check(&out[0].path);

    assert!(Organize
        .validate(&OrganizeOptions { pages: vec![] })
        .is_err());
}

#[test]
fn crop_sets_cropbox_within_mediabox() {
    let dir = tempfile::tempdir().unwrap();
    let opts = CropOptions {
        area: CropArea::Margins {
            top: 100.0,
            right: 50.0,
            bottom: 100.0,
            left: 50.0,
        },
        pages: Default::default(),
    };
    let out = run(&Crop, &["simple.pdf"], &opts, dir.path());
    let doc = load(&out[0]);
    let first = doc.get_pages()[&1];
    let crop: Vec<f32> = doc
        .get_dictionary(first)
        .unwrap()
        .get(b"CropBox")
        .unwrap()
        .as_array()
        .unwrap()
        .iter()
        .map(|o| o.as_float().unwrap())
        .collect();
    assert_eq!(crop, vec![50.0, 100.0, 545.0, 742.0]);

    let bad = CropOptions {
        area: CropArea::Margins {
            top: 500.0,
            right: 0.0,
            bottom: 500.0,
            left: 0.0,
        },
        pages: Default::default(),
    };
    let ctx = RunContext {
        progress: &NoProgress,
        cancel: &CancelToken::new(),
        scratch: dir.path(),
    };
    assert!(Crop
        .run(&[InputFile::new(fixture("simple.pdf"))], &bad, &ctx)
        .is_err());
}

#[cfg(feature = "pdfium")]
mod visual {
    use super::*;
    use pdf_core::raster;

    fn pdfium() -> bool {
        match raster::init(None) {
            Ok(_) => true,
            Err(e) if std::env::var_os("LABOITEPDF_REQUIRE_PDFIUM").is_some() => panic!("{e}"),
            Err(_) => false,
        }
    }

    #[test]
    fn page_numbers_text_and_position() {
        if !pdfium() {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let opts = PageNumberOptions {
            position: Anchor::BottomRight,
            format: "Page {n} sur {total}".into(),
            first_page: 2,
            start_number: 1,
            ..Default::default()
        };
        let out = run(&PageNumbers, &["simple.pdf"], &opts, dir.path());
        let texts = raster::page_texts(&InputFile::new(&out[0].path)).unwrap();
        assert!(!texts[0].contains("sur"), "la page 1 n'est pas numérotée");
        assert!(texts[1].contains("Page 1 sur 2"), "{:?}", texts[1]);
        assert!(texts[2].contains("Page 2 sur 2"));

        // Aligné à droite : de l'encre dans le quart inférieur droit.
        let (w, h, px) = raster::render_rgba(&InputFile::new(&out[0].path), 1, 400).unwrap();
        let dark_in = |x0: u32, x1: u32, y0: u32, y1: u32| {
            (y0..y1).any(|y| (x0..x1).any(|x| px[((y * w + x) * 4) as usize] < 128))
        };
        assert!(dark_in(w * 3 / 4, w - 10, h * 93 / 100, h * 97 / 100));
    }

    #[test]
    fn content_box_detects_margins() {
        if !pdfium() {
            return;
        }
        let b = raster::content_box(&InputFile::new(fixture("simple.pdf")), 0)
            .unwrap()
            .unwrap();
        // Le cadre des fixtures est à 36 pt du bord (≈ 6 % de 595 pt).
        assert!((b[0] - 36.0 / 595.0).abs() < 0.02, "{b:?}");
        assert!((b[2] - (595.0 - 72.0) / 595.0).abs() < 0.04, "{b:?}");
    }
}
