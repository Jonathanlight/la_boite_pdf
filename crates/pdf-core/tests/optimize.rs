#![allow(clippy::unwrap_used, clippy::expect_used)] // tests : un échec doit paniquer

use std::path::{Path, PathBuf};
use std::sync::{mpsc, Arc};
use std::time::Duration;

use lopdf::{dictionary, Document, Object, Stream};
use pdf_core::document;
use pdf_core::jobs::{JobEvent, JobQueue, JobRequest};
use pdf_core::output::OutputSettings;
use pdf_core::progress::{CancelToken, NoProgress};
use pdf_core::qpdf::Permissions;
use pdf_core::secret::Password;
use pdf_core::tools::compress::{Compress, CompressOptions, Level};
use pdf_core::tools::protect::{Protect, ProtectOptions, Unlock, UnlockOptions};
use pdf_core::tools::repair::{Repair, RepairOptions};
use pdf_core::tools::watermark::{Mark, Placement, Watermark, WatermarkOptions};
use pdf_core::workspace::TempWorkspace;
use pdf_core::{tools, Error, InputFile, Produced, RunContext, Tool};

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fixtures")
        .join(name)
}

fn qpdf_available() -> bool {
    if pdf_core::qpdf::locate().is_ok() {
        return true;
    }
    assert!(
        std::env::var_os("LABOITEPDF_REQUIRE_QPDF").is_none(),
        "qpdf requis"
    );
    false
}

fn run<T: Tool>(
    tool: &T,
    inputs: Vec<InputFile>,
    opts: &T::Options,
    scratch: &Path,
) -> pdf_core::Result<Vec<Produced>> {
    tool.validate(opts)?;
    let ctx = RunContext {
        progress: &NoProgress,
        cancel: &CancelToken::new(),
        scratch,
    };
    tool.run(&inputs, opts, &ctx)
}

/// PDF d'une page avec une grande image « photo » en Flate, présente deux
/// fois (deux objets identiques) pour tester la déduplication.
fn photo_pdf(dir: &Path) -> PathBuf {
    let (w, h) = (2400u32, 1600u32);
    let mut px = Vec::with_capacity((w * h * 3) as usize);
    let mut seed = 12345u32;
    for y in 0..h {
        for x in 0..w {
            seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12345);
            let noise = (seed >> 24) as i32 % 12 - 6;
            let r = ((x * 255 / w) as i32 + noise).clamp(0, 255) as u8;
            let g = ((y * 255 / h) as i32 + noise).clamp(0, 255) as u8;
            let b = (((x + y) * 128 / (w + h)) as i32 + 64 + noise).clamp(0, 255) as u8;
            px.extend_from_slice(&[r, g, b]);
        }
    }
    let mut doc = Document::with_version("1.7");
    let pages_id = doc.new_object_id();
    let image = || {
        let mut s = Stream::new(
            dictionary! { "Type" => "XObject", "Subtype" => "Image", "Width" => i64::from(w), "Height" => i64::from(h),
            "ColorSpace" => "DeviceRGB", "BitsPerComponent" => 8 },
            px.clone(),
        );
        s.compress().unwrap();
        s
    };
    let im1 = doc.add_object(image());
    let im2 = doc.add_object(image());
    let content = doc.add_object(Stream::new(
        dictionary! {},
        b"q 500 0 0 333 50 400 cm /Im1 Do Q q 200 0 0 133 50 100 cm /Im2 Do Q".to_vec(),
    ));
    let page = doc.add_object(dictionary! {
        "Type" => "Page", "Parent" => pages_id, "MediaBox" => vec![0.into(), 0.into(), 595.into(), 842.into()],
        "Contents" => content, "Resources" => dictionary! { "XObject" => dictionary! { "Im1" => im1, "Im2" => im2 } },
    });
    doc.objects.insert(
        pages_id,
        Object::Dictionary(
            dictionary! { "Type" => "Pages", "Kids" => vec![page.into()], "Count" => 1 },
        ),
    );
    let cat = doc.add_object(dictionary! { "Type" => "Catalog", "Pages" => pages_id });
    doc.trailer.set("Root", cat);
    let path = dir.join("photo.pdf");
    doc.save(&path).unwrap();
    path
}

#[test]
fn compress_recodes_images_and_dedupes() {
    let dir = tempfile::tempdir().unwrap();
    let src = photo_pdf(dir.path());
    let out = run(
        &Compress,
        vec![InputFile::new(&src)],
        &CompressOptions {
            level: Level::Recommended,
        },
        dir.path(),
    )
    .unwrap();
    let r = out[0].report.clone().unwrap();
    assert_eq!(r["images_recompressed"], 1, "{r}");
    assert_eq!(r["duplicates_removed"], 1, "{r}");
    assert!(r["saved_percent"].as_f64().unwrap() > 50.0, "{r}");
    let after = std::fs::metadata(&out[0].path).unwrap().len();
    assert_eq!(r["size_after"].as_u64().unwrap(), after);
    let doc = document::open(&InputFile::new(&out[0].path)).unwrap().doc;
    assert_eq!(doc.get_pages().len(), 1);

    let extreme = run(
        &Compress,
        vec![InputFile::new(&src)],
        &CompressOptions {
            level: Level::Extreme,
        },
        dir.path(),
    )
    .unwrap();
    let low = run(
        &Compress,
        vec![InputFile::new(&src)],
        &CompressOptions { level: Level::Low },
        dir.path(),
    )
    .unwrap();
    let size = |p: &Produced| std::fs::metadata(&p.path).unwrap().len();
    assert!(size(&extreme[0]) < size(&out[0]) && size(&out[0]) < size(&low[0]));
}

#[test]
fn compress_never_returns_a_bigger_file() {
    let dir = tempfile::tempdir().unwrap();
    let out = run(
        &Compress,
        vec![InputFile::new(fixture("simple.pdf"))],
        &CompressOptions::default(),
        dir.path(),
    )
    .unwrap();
    let before = std::fs::metadata(fixture("simple.pdf")).unwrap().len();
    assert!(std::fs::metadata(&out[0].path).unwrap().len() <= before);
}

#[test]
fn protect_and_unlock_roundtrip() {
    if !qpdf_available() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let opts = ProtectOptions {
        user_password: Some(Password::new("ouvrir")),
        owner_password: Some(Password::new("proprio")),
        permissions: Permissions {
            print: false,
            copy: false,
            ..Default::default()
        },
    };
    let out = run(
        &Protect,
        vec![InputFile::new(fixture("simple.pdf"))],
        &opts,
        dir.path(),
    )
    .unwrap();
    assert!(matches!(
        document::open(&InputFile::new(&out[0].path)).err(),
        Some(Error::PasswordRequired { .. })
    ));
    let opened =
        document::open(&InputFile::new(&out[0].path).with_password(Password::new("ouvrir")))
            .unwrap();
    assert!(opened.was_encrypted);
    // Le JSON des options ne contient jamais les mots de passe.
    let json = serde_json::to_string(&opts).unwrap();
    assert!(!json.contains("ouvrir") && !json.contains("proprio"));

    let unlocked = run(
        &Unlock,
        vec![InputFile::new(&out[0].path).with_password(Password::new("ouvrir"))],
        &UnlockOptions::default(),
        dir.path(),
    )
    .unwrap();
    let plain = document::open(&InputFile::new(&unlocked[0].path)).unwrap();
    assert!(!plain.was_encrypted);

    // Sans mot de passe : refus, pas de contournement.
    let r = run(
        &Unlock,
        vec![InputFile::new(fixture("encrypted-aes256.pdf"))],
        &UnlockOptions::default(),
        dir.path(),
    );
    assert!(matches!(r, Err(Error::PasswordRequired { .. })));
    // Mot de passe vide refusé à la protection.
    assert!(Protect.validate(&ProtectOptions::default()).is_err());
}

#[test]
fn owner_only_protection_opens_without_password() {
    if !qpdf_available() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let opts = ProtectOptions {
        user_password: None,
        owner_password: Some(Password::new("proprio")),
        permissions: Permissions {
            copy: false,
            ..Default::default()
        },
    };
    let out = run(
        &Protect,
        vec![InputFile::new(fixture("simple.pdf"))],
        &opts,
        dir.path(),
    )
    .unwrap();
    let pdf = document::open(&InputFile::new(&out[0].path)).unwrap();
    assert!(pdf.was_encrypted);
}

#[test]
fn repair_recovers_damaged_file() {
    if !qpdf_available() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    // simple.pdf sans sa table xref ni son trailer.
    let bytes = std::fs::read(fixture("simple.pdf")).unwrap();
    let cut = bytes.windows(4).rposition(|w| w == b"xref").unwrap();
    let damaged = dir.path().join("damaged.pdf");
    std::fs::write(&damaged, &bytes[..cut]).unwrap();
    let out = run(
        &Repair,
        vec![InputFile::new(&damaged)],
        &RepairOptions::default(),
        dir.path(),
    )
    .unwrap();
    let r = out[0].report.clone().unwrap();
    assert_eq!(r["pages_after"], 3, "{r}");
    assert!(!r["messages"].as_array().unwrap().is_empty(), "{r}");
    assert!(r["was_readable"] == false);

    let ok = run(
        &Repair,
        vec![InputFile::new(fixture("simple.pdf"))],
        &RepairOptions::default(),
        dir.path(),
    )
    .unwrap();
    assert!(ok[0].report.clone().unwrap()["was_readable"] == true);
}

#[test]
fn job_queue_keeps_the_original_protection() {
    if !qpdf_available() {
        return;
    }
    let base = tempfile::tempdir().unwrap();
    let out_dir = tempfile::tempdir().unwrap();
    let queue = JobQueue::new(TempWorkspace::new(Some(base.path())).unwrap(), 1).unwrap();
    let (tx, rx) = mpsc::channel();
    let tx = parking_lot::Mutex::new(tx);
    queue
        .submit(
            JobRequest {
                tool: tools::find("rotate").unwrap(),
                inputs: vec![InputFile::new(fixture("encrypted-aes256.pdf"))
                    .with_password(Password::new("secret"))],
                options: serde_json::Value::Null,
                output: OutputSettings {
                    dir: Some(out_dir.path().to_path_buf()),
                    ..Default::default()
                },
            },
            Arc::new(move |e| {
                let _ = tx.lock().send(e);
            }),
        )
        .unwrap();
    let mut produced = None;
    loop {
        match rx.recv_timeout(Duration::from_secs(60)).unwrap() {
            JobEvent::TaskSucceeded {
                outputs, warnings, ..
            } => {
                assert_eq!(warnings, vec!["protection_kept".to_owned()]);
                produced = outputs.into_iter().next();
            }
            JobEvent::TaskFailed { error, .. } => panic!("{}", error.message),
            JobEvent::JobFinished { .. } => break,
            _ => {}
        }
    }
    let path = produced.unwrap();
    assert!(matches!(
        document::open(&InputFile::new(&path)).err(),
        Some(Error::PasswordRequired { .. })
    ));
    assert!(document::open(&InputFile::new(&path).with_password(Password::new("secret"))).is_ok());
}

#[test]
fn watermark_validation() {
    let bad = WatermarkOptions {
        opacity: 2.0,
        ..Default::default()
    };
    assert!(Watermark.validate(&bad).is_err());
    let empty = WatermarkOptions {
        mark: Mark::Text {
            text: " ".into(),
            font: Default::default(),
            size: 40.0,
            color: "#000000".into(),
        },
        ..Default::default()
    };
    assert!(Watermark.validate(&empty).is_err());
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
    fn text_watermark_is_drawn_translucent() {
        if !pdfium() {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let opts = WatermarkOptions {
            mark: Mark::Text {
                text: "BROUILLON".into(),
                font: Default::default(),
                size: 90.0,
                color: "#000000".into(),
            },
            rotation: 0.0,
            opacity: 0.3,
            ..Default::default()
        };
        let out = run(
            &Watermark,
            vec![InputFile::new(fixture("simple.pdf"))],
            &opts,
            dir.path(),
        )
        .unwrap();
        let texts = raster::page_texts(&InputFile::new(&out[0].path)).unwrap();
        assert!(texts.iter().all(|t| t.contains("BROUILLON")));
        // Au centre : de l'encre grisée (30 %), jamais du noir plein.
        let (w, h, px) = raster::render_rgba(&InputFile::new(&out[0].path), 0, 400).unwrap();
        let row = h / 2 - 4;
        // Milieu de la page seulement : le cadre du fixture est noir.
        let darkest = (w / 4..w * 3 / 4)
            .map(|x| px[((row * w + x) * 4) as usize])
            .min()
            .unwrap();
        assert!((140..235).contains(&darkest), "{darkest}");
    }

    #[test]
    fn image_watermark_mosaic_below() {
        if !pdfium() {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let png = dir.path().join("logo.png");
        image::RgbaImage::from_pixel(64, 32, image::Rgba([200, 0, 0, 255]))
            .save(&png)
            .unwrap();
        let opts = WatermarkOptions {
            mark: Mark::Image {
                path: png,
                width: 0.15,
            },
            placement: Placement::Mosaic,
            opacity: 1.0,
            below: true,
            rotation: 0.0,
            ..Default::default()
        };
        let out = run(
            &Watermark,
            vec![InputFile::new(fixture("simple.pdf"))],
            &opts,
            dir.path(),
        )
        .unwrap();
        let (w, h, px) = raster::render_rgba(&InputFile::new(&out[0].path), 0, 300).unwrap();
        let reds = (0..h)
            .flat_map(|y| (0..w).map(move |x| (x, y)))
            .filter(|(x, y)| {
                let i = ((y * w + x) * 4) as usize;
                px[i] > 180 && px[i + 1] < 60 && px[i + 2] < 60
            })
            .count();
        // Mosaïque : beaucoup de motifs rouges répartis sur la page.
        assert!(reds > (w * h / 20) as usize, "{reds}");
    }
}
