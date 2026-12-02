#![allow(clippy::unwrap_used, clippy::expect_used)] // tests : un échec doit paniquer

use std::path::{Path, PathBuf};

use pdf_core::document;
use pdf_core::progress::{CancelToken, NoProgress};
use pdf_core::secret::Password;
use pdf_core::tools::sign::{Content, PageTarget, Placement, Sign, SignOptions};
use pdf_core::{Error, InputFile, RunContext, Tool};

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fixtures")
        .join(name)
}

const BLOCK: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 100 40"><path d="M0 0H100V40H0Z"/></svg>"#;
const BLUE: &str = "#2440C9";

fn block(pages: PageTarget, x: f64, y: f64) -> Placement {
    Placement {
        pages,
        x,
        y,
        width: 100.0,
        height: 40.0,
        rotation: 0.0,
        opacity: None,
        multiply: false,
        content: Content::Svg {
            svg: BLOCK.into(),
            color: BLUE.into(),
            keep_colors: false,
        },
    }
}

fn run(
    input: InputFile,
    opts: &SignOptions,
    scratch: &Path,
) -> pdf_core::Result<Vec<pdf_core::Produced>> {
    Sign.validate(opts)?;
    let ctx = RunContext {
        progress: &NoProgress,
        cancel: &CancelToken::new(),
        scratch,
    };
    Sign.run(&[input], opts, &ctx)
}

fn page_has_xobject_call(path: &Path, page: u32) -> bool {
    let pdf = document::open(&InputFile::new(path)).unwrap();
    let id = pdf.doc.get_pages()[&page];
    let content = pdf.doc.get_page_content(id);
    String::from_utf8_lossy(&content).contains("/LbpSig")
}

#[test]
fn signature_is_flattened_not_an_annotation() {
    let scratch = tempfile::tempdir().unwrap();
    let opts = SignOptions {
        placements: vec![block(PageTarget::Page { page: 2 }, 0.5, 0.6)],
        incremental: false,
    };
    let out = run(InputFile::new(fixture("simple.pdf")), &opts, scratch.path()).unwrap();
    let pdf = document::open(&InputFile::new(&out[0].path)).unwrap();
    for (_, id) in pdf.doc.get_pages() {
        let page = pdf.doc.get_dictionary(id).unwrap();
        assert!(
            page.get(b"Annots").is_err(),
            "aucune annotation ne doit être ajoutée"
        );
    }
    assert!(!page_has_xobject_call(&out[0].path, 1));
    assert!(page_has_xobject_call(&out[0].path, 2));
}

#[test]
fn all_pages_with_exclusions() {
    let scratch = tempfile::tempdir().unwrap();
    let opts = SignOptions {
        placements: vec![block(PageTarget::All { exclude: vec![2] }, 0.8, 0.9)],
        incremental: false,
    };
    let out = run(InputFile::new(fixture("simple.pdf")), &opts, scratch.path()).unwrap();
    let flags: Vec<bool> = (1..=3)
        .map(|p| page_has_xobject_call(&out[0].path, p))
        .collect();
    assert_eq!(flags, vec![true, false, true]);
}

#[test]
fn incremental_update_keeps_original_bytes() {
    let scratch = tempfile::tempdir().unwrap();
    let opts = SignOptions {
        placements: vec![block(PageTarget::Page { page: 1 }, 0.1, 0.1)],
        incremental: true,
    };
    let src = fixture("simple.pdf");
    let out = run(InputFile::new(&src), &opts, scratch.path()).unwrap();
    let original = std::fs::read(&src).unwrap();
    let signed = std::fs::read(&out[0].path).unwrap();
    assert!(signed.len() > original.len());
    assert_eq!(&signed[..original.len()], original.as_slice());
    assert!(page_has_xobject_call(&out[0].path, 1));
}

#[test]
fn encrypted_input_stays_encrypted_in_incremental_mode() {
    let scratch = tempfile::tempdir().unwrap();
    let opts = SignOptions {
        placements: vec![block(PageTarget::Page { page: 1 }, 0.1, 0.1)],
        incremental: true,
    };
    let input =
        InputFile::new(fixture("encrypted-aes256.pdf")).with_password(Password::new("secret"));
    let out = run(input, &opts, scratch.path()).unwrap();
    assert!(out[0].warnings.is_empty(), "{:?}", out[0].warnings);
    assert!(matches!(
        document::open(&InputFile::new(&out[0].path)).err(),
        Some(Error::PasswordRequired { .. })
    ));
    let reopened = InputFile::new(&out[0].path).with_password(Password::new("secret"));
    assert!(document::open(&reopened).is_ok());
}

#[test]
fn full_rewrite_of_encrypted_input_warns() {
    let scratch = tempfile::tempdir().unwrap();
    let opts = SignOptions {
        placements: vec![block(PageTarget::Page { page: 1 }, 0.1, 0.1)],
        incremental: false,
    };
    let input =
        InputFile::new(fixture("encrypted-aes256.pdf")).with_password(Password::new("secret"));
    let out = run(input, &opts, scratch.path()).unwrap();
    assert_eq!(out[0].warnings, vec!["output_not_encrypted".to_owned()]);
}

#[test]
fn out_of_range_page_is_a_clean_error() {
    let scratch = tempfile::tempdir().unwrap();
    let opts = SignOptions {
        placements: vec![block(PageTarget::Page { page: 9 }, 0.1, 0.1)],
        incremental: false,
    };
    let r = run(InputFile::new(fixture("simple.pdf")), &opts, scratch.path());
    assert!(matches!(
        r,
        Err(Error::PageOutOfRange { page: 9, count: 3 })
    ));
}

#[cfg(feature = "pdfium")]
mod visual {
    use super::*;
    use pdf_core::raster;

    fn pdfium_available() -> bool {
        match raster::init(None) {
            Ok(_) => true,
            Err(e) if std::env::var_os("LABOITEPDF_REQUIRE_PDFIUM").is_some() => {
                panic!("PDFium requis : {e}")
            }
            Err(_) => false,
        }
    }

    const W: u16 = 600;

    fn px(img: &(u32, u32, Vec<u8>), x: u32, y: u32) -> [u8; 4] {
        let i = ((y * img.0 + x) * 4) as usize;
        [img.2[i], img.2[i + 1], img.2[i + 2], img.2[i + 3]]
    }

    fn is_blue(p: [u8; 4]) -> bool {
        p[2] > 150 && p[0] < 80 && p[1] < 100
    }

    /// Rectangle en pixels (x0, y0, x1, y1) d'un élément placé.
    fn rect_px(page_w: f64, page_h: f64, img_w: u32, x: f64, y: f64) -> (u32, u32, u32, u32) {
        let s = f64::from(img_w) / page_w;
        let left = x * page_w * s;
        let top = y * page_h * s;
        (
            left as u32,
            top as u32,
            (left + 100.0 * s) as u32,
            (top + 40.0 * s) as u32,
        )
    }

    /// Hors de la zone signée, le rendu est identique au pixel près ; dans
    /// la zone, la signature est bien dessinée à l'endroit voulu.
    #[test]
    fn rendering_is_unchanged_outside_the_signature() {
        if !pdfium_available() {
            return;
        }
        let scratch = tempfile::tempdir().unwrap();
        let opts = SignOptions {
            placements: vec![block(PageTarget::Page { page: 1 }, 0.4, 0.55)],
            incremental: false,
        };
        let src = fixture("simple.pdf");
        let out = run(InputFile::new(&src), &opts, scratch.path()).unwrap();
        let before = raster::render_rgba(&InputFile::new(&src), 0, W).unwrap();
        let after = raster::render_rgba(&InputFile::new(&out[0].path), 0, W).unwrap();
        assert_eq!((before.0, before.1), (after.0, after.1));

        let (x0, y0, x1, y1) = rect_px(595.0, 842.0, before.0, 0.4, 0.55);
        let margin = 2;
        let mut changed_outside = 0;
        for y in 0..before.1 {
            for x in 0..before.0 {
                let inside =
                    x + margin >= x0 && x <= x1 + margin && y + margin >= y0 && y <= y1 + margin;
                if !inside && px(&before, x, y) != px(&after, x, y) {
                    changed_outside += 1;
                }
            }
        }
        assert_eq!(changed_outside, 0, "pixels modifiés hors de la signature");
        assert!(is_blue(px(&after, (x0 + x1) / 2, (y0 + y1) / 2)));
    }

    /// Page tournée par héritage (/Rotate 90 sur /Pages) : la signature
    /// apparaît là où l'utilisateur l'a posée, dans le sens de lecture.
    #[test]
    fn placement_follows_page_rotation() {
        if !pdfium_available() {
            return;
        }
        let scratch = tempfile::tempdir().unwrap();
        let opts = SignOptions {
            placements: vec![block(PageTarget::Page { page: 1 }, 0.1, 0.2)],
            incremental: false,
        };
        let out = run(
            InputFile::new(fixture("inherited-rotate.pdf")),
            &opts,
            scratch.path(),
        )
        .unwrap();
        let img = raster::render_rgba(&InputFile::new(&out[0].path), 0, W).unwrap();
        assert!(img.0 > img.1, "page affichée en paysage");
        let (x0, y0, x1, y1) = rect_px(842.0, 595.0, img.0, 0.1, 0.2);
        assert!(is_blue(px(&img, (x0 + x1) / 2, (y0 + y1) / 2)));
        // L'élément fait 100 × 40 : il est plus large que haut à l'écran.
        assert!(is_blue(px(&img, x0 + 4, (y0 + y1) / 2)));
        assert!(is_blue(px(&img, x1 - 4, (y0 + y1) / 2)));
        assert!(!is_blue(px(&img, (x0 + x1) / 2, y1 + 8)));
    }

    #[test]
    fn text_elements_stay_real_text() {
        if !pdfium_available() {
            return;
        }
        let scratch = tempfile::tempdir().unwrap();
        let opts = SignOptions {
            placements: vec![Placement {
                pages: PageTarget::Page { page: 1 },
                x: 0.1,
                y: 0.7,
                width: 160.0,
                height: 16.0,
                rotation: 0.0,
                opacity: None,
                multiply: false,
                content: Content::Text {
                    text: "Lu et approuvé, le 02/12/2026".into(),
                    color: "#000000".into(),
                },
            }],
            incremental: false,
        };
        let out = run(InputFile::new(fixture("simple.pdf")), &opts, scratch.path()).unwrap();
        let texts = raster::page_texts(&InputFile::new(&out[0].path)).unwrap();
        assert!(
            texts[0].contains("Lu et approuvé, le 02/12/2026"),
            "{:?}",
            texts[0]
        );
    }
}
