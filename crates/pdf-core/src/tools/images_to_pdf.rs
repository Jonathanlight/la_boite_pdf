//! Images → PDF : JPG, PNG, WebP, TIFF (et HEIC sous macOS). Format de page
//! (A4, Letter, ajusté à l'image), orientation, marges, un PDF par image ou
//! un seul PDF.
//!
//! Les JPEG sont intégrés tels quels (aucune perte), sauf s'ils portent une
//! rotation EXIF (photos de téléphone) : ils sont alors redressés.

use std::io::Cursor;
use std::path::{Path, PathBuf};

use image::{DynamicImage, ImageDecoder, ImageFormat, ImageReader};
use lopdf::{dictionary, Document, Object, ObjectId, Stream};
use serde::{Deserialize, Serialize};

use super::common::{produce, stem};
use crate::document;
use crate::error::{Error, Result};
use crate::svg::fmt_num;
use crate::tool::{Category, InputFile, InputMode, Produced, RunContext, Tool, ToolMeta};

/// Extensions d'image reconnues.
pub const IMAGE_EXTENSIONS: &[&str] =
    &["jpg", "jpeg", "png", "webp", "tif", "tiff", "heic", "heif"];

/// Entrées des outils qui acceptent un PDF ou une image : l'image est
/// d'abord mise en page dans un PDF (voir [`image_as_pdf`]).
pub const PDF_OR_IMAGES: &[&str] = &[
    "pdf", "jpg", "jpeg", "png", "webp", "tif", "tiff", "heic", "heif",
];

pub fn is_image(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| IMAGE_EXTENSIONS.iter().any(|x| x.eq_ignore_ascii_case(e)))
}

/// Met une image sur une page A4 (sans marge, orientation selon l'image)
/// dans `dir`, sous le nom de l'image : `photo.jpg` donne `photo.pdf`, si
/// bien que les fichiers produits portent le nom d'origine.
pub fn image_as_pdf(path: &Path, dir: &Path) -> Result<PathBuf> {
    let o = ImagesToPdfOptions {
        page_size: PageSize::A4,
        orientation: Orientation::Auto,
        margin: 0.0,
        single: true,
    };
    let mut doc = build(vec![embed(path)?], &o);
    std::fs::create_dir_all(dir).map_err(|e| Error::io(dir, e))?;
    let dest = dir.join(format!("{}.pdf", stem(path)));
    doc.compress();
    document::save(&mut doc, &dest)?;
    Ok(dest)
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PageSize {
    #[default]
    A4,
    Letter,
    /// Page à la taille de l'image (96 ppp).
    Fit,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Orientation {
    /// Paysage pour une image plus large que haute.
    #[default]
    Auto,
    Portrait,
    Landscape,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct ImagesToPdfOptions {
    pub page_size: PageSize,
    pub orientation: Orientation,
    /// Marge, en points.
    pub margin: f64,
    /// Un seul PDF pour toutes les images (dans l'ordre), sinon un par image.
    pub single: bool,
}

impl Default for ImagesToPdfOptions {
    fn default() -> Self {
        ImagesToPdfOptions {
            page_size: PageSize::A4,
            orientation: Orientation::Auto,
            margin: 20.0,
            single: true,
        }
    }
}

pub struct ImagesToPdf;

/// Image prête à être intégrée : dictionnaire et données du XObject.
struct Embedded {
    width: u32,
    height: u32,
    stream: Stream,
    smask: Option<Stream>,
}

fn bad(path: &Path, detail: impl Into<String>) -> Error {
    Error::MalformedPdf {
        path: path.to_path_buf(),
        detail: detail.into(),
    }
}

/// Aperçu PNG réduit (côté le plus long ≤ `max` px), pour l'interface.
pub fn thumbnail_png(path: &Path, max: u32) -> Result<Vec<u8>> {
    let (_, _, img) = load_image(path)?;
    let img = if img.width().max(img.height()) > max {
        img.resize(max, max, image::imageops::FilterType::Triangle)
    } else {
        img
    };
    let mut png = Vec::new();
    img.write_to(&mut Cursor::new(&mut png), ImageFormat::Png)
        .map_err(|e| bad(path, e.to_string()))?;
    Ok(png)
}

pub(crate) fn load_image(path: &Path) -> Result<(Vec<u8>, Option<ImageFormat>, DynamicImage)> {
    let ext = path
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    let bytes = if ext == "heic" || ext == "heif" {
        heic_to_png(path)?
    } else {
        std::fs::read(path).map_err(|e| Error::io(path, e))?
    };
    let mut reader = ImageReader::new(Cursor::new(&bytes))
        .with_guessed_format()
        .map_err(|e| Error::io(path, e))?;
    let format = reader.format();
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(30_000);
    limits.max_image_height = Some(30_000);
    limits.max_alloc = Some(1024 * 1024 * 1024);
    reader.limits(limits);
    let mut decoder = reader
        .into_decoder()
        .map_err(|e| bad(path, e.to_string()))?;
    let orientation = decoder
        .orientation()
        .unwrap_or(image::metadata::Orientation::NoTransforms);
    let mut img = DynamicImage::from_decoder(decoder).map_err(|e| bad(path, e.to_string()))?;
    if orientation != image::metadata::Orientation::NoTransforms {
        img.apply_orientation(orientation);
        // Les octets d'origine ne correspondent plus : pas d'intégration directe.
        return Ok((Vec::new(), None, img));
    }
    Ok((bytes, format, img))
}

#[cfg(target_os = "macos")]
fn heic_to_png(path: &Path) -> Result<Vec<u8>> {
    let dir = tempfile::tempdir().map_err(|e| Error::io(path, e))?;
    let out = dir.path().join("image.png");
    let st = std::process::Command::new("/usr/bin/sips")
        .args(["-s", "format", "png"])
        .arg(path)
        .arg("--out")
        .arg(&out)
        .output()
        .map_err(|e| Error::io(path, e))?;
    if !st.status.success() {
        return Err(bad(path, "conversion HEIC impossible"));
    }
    std::fs::read(&out).map_err(|e| Error::io(&out, e))
}

#[cfg(not(target_os = "macos"))]
fn heic_to_png(path: &Path) -> Result<Vec<u8>> {
    Err(Error::MissingComponent(format!(
        "décodeur HEIC indisponible sur ce système ({})",
        path.display()
    )))
}

fn embed(path: &Path) -> Result<Embedded> {
    let (bytes, format, img) = load_image(path)?;
    let (w, h) = (img.width(), img.height());
    if w == 0 || h == 0 {
        return Err(bad(path, "image vide"));
    }
    let channels = img.color().channel_count();
    // JPEG RVB ou gris : intégration directe, sans recodage.
    if format == Some(ImageFormat::Jpeg) && (channels == 3 || channels == 1) {
        let cs = if channels == 3 {
            "DeviceRGB"
        } else {
            "DeviceGray"
        };
        let stream = Stream::new(
            dictionary! { "Type" => "XObject", "Subtype" => "Image", "Width" => i64::from(w), "Height" => i64::from(h),
                "ColorSpace" => cs, "BitsPerComponent" => 8, "Filter" => "DCTDecode" },
            bytes,
        )
        .with_compression(false);
        return Ok(Embedded {
            width: w,
            height: h,
            stream,
            smask: None,
        });
    }
    let has_alpha = img.color().has_alpha();
    let gray = matches!(
        img,
        DynamicImage::ImageLuma8(_)
            | DynamicImage::ImageLuma16(_)
            | DynamicImage::ImageLumaA8(_)
            | DynamicImage::ImageLumaA16(_)
    );
    let (cs, data) = if gray {
        ("DeviceGray", img.to_luma8().into_raw())
    } else {
        ("DeviceRGB", img.to_rgb8().into_raw())
    };
    let mut stream = Stream::new(
        dictionary! { "Type" => "XObject", "Subtype" => "Image", "Width" => i64::from(w), "Height" => i64::from(h),
        "ColorSpace" => cs, "BitsPerComponent" => 8 },
        data,
    );
    let _ = stream.compress();
    let smask = if has_alpha {
        let alpha: Vec<u8> = img.to_rgba8().pixels().map(|p| p[3]).collect();
        if alpha.iter().all(|a| *a == 255) {
            None
        } else {
            let mut m = Stream::new(
                dictionary! { "Type" => "XObject", "Subtype" => "Image", "Width" => i64::from(w), "Height" => i64::from(h),
                "ColorSpace" => "DeviceGray", "BitsPerComponent" => 8 },
                alpha,
            );
            let _ = m.compress();
            Some(m)
        }
    } else {
        None
    };
    Ok(Embedded {
        width: w,
        height: h,
        stream,
        smask,
    })
}

fn page_dims(o: &ImagesToPdfOptions, w: u32, h: u32) -> (f64, f64) {
    let (iw, ih) = (f64::from(w) * 0.75, f64::from(h) * 0.75);
    let base = match o.page_size {
        PageSize::A4 => (595.28, 841.89),
        PageSize::Letter => (612.0, 792.0),
        PageSize::Fit => {
            return (
                iw.min(14_400.0) + 2.0 * o.margin,
                ih.min(14_400.0) + 2.0 * o.margin,
            )
        }
    };
    let landscape = match o.orientation {
        Orientation::Auto => w > h,
        Orientation::Portrait => false,
        Orientation::Landscape => true,
    };
    if landscape {
        (base.1, base.0)
    } else {
        base
    }
}

fn add_page(
    doc: &mut Document,
    pages_id: ObjectId,
    img: Embedded,
    o: &ImagesToPdfOptions,
) -> ObjectId {
    let (pw, ph) = page_dims(o, img.width, img.height);
    let (aw, ah) = (
        (pw - 2.0 * o.margin).max(1.0),
        (ph - 2.0 * o.margin).max(1.0),
    );
    let ratio = f64::from(img.width) / f64::from(img.height);
    let (dw, dh) = if aw / ah > ratio {
        (ah * ratio, ah)
    } else {
        (aw, aw / ratio)
    };
    let (x, y) = ((pw - dw) / 2.0, (ph - dh) / 2.0);
    let mut stream = img.stream;
    if let Some(mask) = img.smask {
        let m = doc.add_object(mask);
        stream.dict.set("SMask", m);
    }
    let im = doc.add_object(stream);
    let mut ops = String::from("q ");
    for v in [dw, 0.0, 0.0, dh, x, y] {
        fmt_num(&mut ops, v);
        ops.push(' ');
    }
    ops.push_str("cm /Im1 Do Q");
    let content = doc.add_object(Stream::new(dictionary! {}, ops.into_bytes()));
    doc.add_object(dictionary! {
        "Type" => "Page",
        "Parent" => pages_id,
        "MediaBox" => vec![0.into(), 0.into(), Object::Real(pw as f32), Object::Real(ph as f32)],
        "Resources" => dictionary! { "XObject" => dictionary! { "Im1" => im } },
        "Contents" => content,
    })
}

fn build(images: Vec<Embedded>, o: &ImagesToPdfOptions) -> Document {
    let mut doc = Document::with_version("1.7");
    let pages_id = doc.new_object_id();
    let kids: Vec<Object> = images
        .into_iter()
        .map(|img| add_page(&mut doc, pages_id, img, o).into())
        .collect();
    let count = i64::try_from(kids.len()).unwrap_or(0);
    doc.objects.insert(
        pages_id,
        Object::Dictionary(dictionary! { "Type" => "Pages", "Kids" => kids, "Count" => count }),
    );
    let catalog = doc.add_object(dictionary! { "Type" => "Catalog", "Pages" => pages_id });
    doc.trailer.set("Root", catalog);
    doc
}

impl Tool for ImagesToPdf {
    type Options = ImagesToPdfOptions;

    fn meta(&self) -> ToolMeta {
        ToolMeta {
            id: "images_to_pdf",
            category: Category::Convert,
            input_mode: InputMode::All,
            accepts: IMAGE_EXTENSIONS,
            default_suffix: "",
            path_options: &[],
        }
    }

    fn validate(&self, o: &ImagesToPdfOptions) -> Result<()> {
        if !(0.0..=144.0).contains(&o.margin) {
            return Err(Error::InvalidOptions("marge entre 0 et 144 pt".into()));
        }
        Ok(())
    }

    fn run(
        &self,
        inputs: &[InputFile],
        o: &ImagesToPdfOptions,
        ctx: &RunContext<'_>,
    ) -> Result<Vec<Produced>> {
        let first = inputs.first().ok_or(Error::WrongInputCount {
            expected: "au moins une image",
            got: 0,
        })?;
        let mut images = Vec::with_capacity(inputs.len());
        let mut out = Vec::new();
        for (i, input) in inputs.iter().enumerate() {
            ctx.cancel.check()?;
            let img = embed(&input.path)?;
            if o.single {
                images.push(img);
            } else {
                let mut doc = build(vec![img], o);
                out.push(produce(
                    &mut doc,
                    ctx,
                    format!("{}.pdf", stem(&input.path)),
                    vec![],
                )?);
            }
            ctx.progress.report(i as u64 + 1, inputs.len() as u64);
        }
        if o.single {
            let mut doc = build(images, o);
            out.push(produce(
                &mut doc,
                ctx,
                format!("{}.pdf", stem(&first.path)),
                vec![],
            )?);
        }
        Ok(out)
    }
}
