//! Import d'une signature depuis une image ou une photo de papier :
//! correction de l'éclairage, seuil (automatique ou réglé), recadrage,
//! puis vectorisation en SVG.

use std::path::Path;

use image::{GrayImage, ImageReader, Limits};
use serde::{Deserialize, Serialize};
use visioncortex::{BinaryImage, PathSimplifyMode, PointF64};

use crate::error::{Error, Result};
use crate::svg::fmt_num;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct VectorizeOptions {
    /// Seuil de 0 à 255 sur l'image normalisée ; `None` : automatique (Otsu).
    pub threshold: Option<u8>,
    /// Recadrage en fractions de l'image (x, y, largeur, hauteur).
    pub crop: Option<[f64; 4]>,
    /// Plus grand côté après réduction, en pixels.
    pub max_side: u32,
    /// Joindre un aperçu PNG noir et blanc de l'image entière (avant
    /// recadrage), pour régler le seuil et tracer le recadrage.
    pub preview: bool,
}

impl Default for VectorizeOptions {
    fn default() -> Self {
        VectorizeOptions {
            threshold: None,
            crop: None,
            max_side: 1600,
            preview: false,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct Vectorized {
    pub svg: String,
    /// Seuil effectivement utilisé (utile quand il était automatique).
    pub threshold: u8,
    pub paths: usize,
    /// `data:image/png;base64,…`, si demandé.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub preview_png: Option<String>,
}

/// Aperçu noir et blanc, réduit à 640 px de large au plus.
fn preview_png(normalized: &GrayImage, threshold: u8) -> Result<String> {
    use base64::Engine as _;
    let mut bw = normalized.clone();
    for p in bw.pixels_mut() {
        p[0] = if p[0] < threshold { 0 } else { 255 };
    }
    let img = image::DynamicImage::ImageLuma8(bw);
    let img = if img.width() > 640 {
        img.resize(640, 640, image::imageops::FilterType::Triangle)
    } else {
        img
    };
    let mut png = Vec::new();
    img.write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
        .map_err(|e| Error::Internal(e.to_string()))?;
    Ok(format!(
        "data:image/png;base64,{}",
        base64::engine::general_purpose::STANDARD.encode(png)
    ))
}

fn bad_image(path: &Path, detail: impl Into<String>) -> Error {
    Error::MalformedPdf {
        path: path.to_path_buf(),
        detail: detail.into(),
    }
}

fn load(path: &Path) -> Result<image::DynamicImage> {
    let ext = path
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    if ext == "heic" || ext == "heif" {
        return load_heic(path);
    }
    let mut reader = ImageReader::open(path)
        .map_err(|e| Error::io(path, e))?
        .with_guessed_format()
        .map_err(|e| Error::io(path, e))?;
    // Protection contre les images piégées (dimensions démesurées).
    let mut limits = Limits::default();
    limits.max_image_width = Some(20_000);
    limits.max_image_height = Some(20_000);
    limits.max_alloc = Some(512 * 1024 * 1024);
    reader.limits(limits);
    reader.decode().map_err(|e| bad_image(path, e.to_string()))
}

/// HEIC : le décodeur libre (libheif) est sous LGPL ; on passe par l'outil
/// du système sous macOS et on refuse ailleurs.
#[cfg(target_os = "macos")]
fn load_heic(path: &Path) -> Result<image::DynamicImage> {
    let dir = tempfile::tempdir().map_err(|e| Error::io(path, e))?;
    let out = dir.path().join("image.png");
    let status = std::process::Command::new("/usr/bin/sips")
        .args(["-s", "format", "png"])
        .arg(path)
        .arg("--out")
        .arg(&out)
        .output()
        .map_err(|e| Error::io(path, e))?;
    if !status.status.success() {
        return Err(bad_image(path, "conversion HEIC impossible"));
    }
    load(&out)
}

#[cfg(not(target_os = "macos"))]
fn load_heic(path: &Path) -> Result<image::DynamicImage> {
    Err(Error::MissingComponent(format!(
        "décodeur HEIC indisponible sur ce système ({})",
        path.display()
    )))
}

/// Divise chaque pixel par la luminosité locale (flou de grand rayon) : une
/// photo éclairée de travers devient un fond uniforme.
fn normalize_lighting(gray: &GrayImage) -> GrayImage {
    let (w, h) = (gray.width() as usize, gray.height() as usize);
    let radius = (w.max(h) / 16).max(8);
    // Image intégrale pour un flou boîte en O(1) par pixel.
    let mut integral = vec![0u64; (w + 1) * (h + 1)];
    for y in 0..h {
        let mut row = 0u64;
        for x in 0..w {
            row += u64::from(gray.as_raw()[y * w + x]);
            integral[(y + 1) * (w + 1) + x + 1] = integral[y * (w + 1) + x + 1] + row;
        }
    }
    let mut out = GrayImage::new(gray.width(), gray.height());
    for y in 0..h {
        let (y0, y1) = (y.saturating_sub(radius), (y + radius + 1).min(h));
        for x in 0..w {
            let (x0, x1) = (x.saturating_sub(radius), (x + radius + 1).min(w));
            let sum = integral[y1 * (w + 1) + x1] + integral[y0 * (w + 1) + x0]
                - integral[y0 * (w + 1) + x1]
                - integral[y1 * (w + 1) + x0];
            let area = ((x1 - x0) * (y1 - y0)) as f64;
            let background = (sum as f64 / area).max(1.0);
            let v = f64::from(gray.as_raw()[y * w + x]) / background * 255.0;
            out.as_mut()[y * w + x] = v.clamp(0.0, 255.0) as u8;
        }
    }
    out
}

/// Seuil d'Otsu : sépare au mieux l'encre du papier.
fn otsu(img: &GrayImage) -> u8 {
    let mut hist = [0u64; 256];
    for &p in img.as_raw() {
        hist[usize::from(p)] += 1;
    }
    let total: u64 = hist.iter().sum();
    let sum_all: f64 = hist
        .iter()
        .enumerate()
        .map(|(i, &c)| i as f64 * c as f64)
        .sum();
    let (mut sum_b, mut w_b, mut best, mut best_t) = (0.0, 0u64, 0.0, 128u8);
    for (t, &count) in hist.iter().enumerate() {
        w_b += count;
        if w_b == 0 {
            continue;
        }
        let w_f = total - w_b;
        if w_f == 0 {
            break;
        }
        sum_b += t as f64 * count as f64;
        let m_b = sum_b / w_b as f64;
        let m_f = (sum_all - sum_b) / w_f as f64;
        let between = w_b as f64 * w_f as f64 * (m_b - m_f).powi(2);
        if between > best {
            best = between;
            best_t = u8::try_from(t).unwrap_or(128);
        }
    }
    best_t
}

/// Niveaux de gris normalisés (éclairage corrigé), transparence = papier.
fn prepare(img: &image::DynamicImage) -> GrayImage {
    let rgba = img.to_rgba8();
    let mut gray = GrayImage::new(rgba.width(), rgba.height());
    for (p, g) in rgba.pixels().zip(gray.pixels_mut()) {
        let a = f64::from(p[3]) / 255.0;
        let lum = 0.299 * f64::from(p[0]) + 0.587 * f64::from(p[1]) + 0.114 * f64::from(p[2]);
        g[0] = (lum * a + 255.0 * (1.0 - a)) as u8;
    }
    normalize_lighting(&gray)
}

pub fn vectorize(path: &Path, opts: &VectorizeOptions) -> Result<Vectorized> {
    let mut img = load(path)?;
    let max = opts.max_side.clamp(64, 4000);
    if img.width() > max || img.height() > max {
        img = img.resize(max, max, image::imageops::FilterType::Triangle);
    }
    let full = prepare(&img);
    let threshold = opts.threshold.unwrap_or_else(|| otsu(&full));
    let preview_png = if opts.preview {
        Some(preview_png(&full, threshold)?)
    } else {
        None
    };
    let mut normalized = full;
    if let Some([cx, cy, cw, ch]) = opts.crop {
        let valid = [cx, cy, cw, ch].iter().all(|v| v.is_finite()) && cw > 0.0 && ch > 0.0;
        if !valid {
            return Err(Error::InvalidOptions("recadrage invalide".into()));
        }
        let (w, h) = (
            f64::from(normalized.width()),
            f64::from(normalized.height()),
        );
        let x = ((cx.clamp(0.0, 1.0) * w) as u32).min(normalized.width() - 1);
        let y = ((cy.clamp(0.0, 1.0) * h) as u32).min(normalized.height() - 1);
        let cw = ((cw.clamp(0.0, 1.0) * w) as u32)
            .min(normalized.width() - x)
            .max(1);
        let ch = ((ch.clamp(0.0, 1.0) * h) as u32)
            .min(normalized.height() - y)
            .max(1);
        normalized = image::imageops::crop_imm(&normalized, x, y, cw, ch).to_image();
    }

    let (w, h) = (normalized.width() as usize, normalized.height() as usize);
    let mut binary = BinaryImage::new_w_h(w, h);
    for (i, &v) in normalized.as_raw().iter().enumerate() {
        if v < threshold {
            binary.set_pixel(i % w, i / w, true);
        }
    }
    let clusters = binary.to_clusters(false);
    // Les taches de quelques pixels (grain du papier) sont ignorées.
    let min_area = ((w * h) / 50_000).max(16);
    let mut body = String::new();
    let (mut bx0, mut by0, mut bx1, mut by1) = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
    let mut paths = 0;
    for cluster in clusters.iter() {
        if cluster.size() < min_area {
            continue;
        }
        let r = &cluster.rect;
        bx0 = bx0.min(f64::from(r.left));
        by0 = by0.min(f64::from(r.top));
        bx1 = bx1.max(f64::from(r.right));
        by1 = by1.max(f64::from(r.bottom));
        let compound = cluster.to_compound_path(
            PathSimplifyMode::Spline,
            60f64.to_radians(),
            4.0,
            10,
            45f64.to_radians(),
        );
        let (d, offset) = compound.to_svg_string(true, PointF64::default(), Some(2));
        body.push_str("<path fill-rule=\"evenodd\" d=\"");
        body.push_str(&d);
        body.push_str("\" transform=\"translate(");
        fmt_num(&mut body, offset.x);
        body.push(',');
        fmt_num(&mut body, offset.y);
        body.push_str(")\"/>");
        paths += 1;
    }
    if paths == 0 {
        return Err(Error::InvalidOptions(
            "aucun tracé détecté : ajustez le seuil".into(),
        ));
    }
    let pad = 4.0;
    let mut svg = String::from("<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"");
    for (i, v) in [
        bx0 - pad,
        by0 - pad,
        bx1 - bx0 + 2.0 * pad,
        by1 - by0 + 2.0 * pad,
    ]
    .iter()
    .enumerate()
    {
        if i > 0 {
            svg.push(' ');
        }
        fmt_num(&mut svg, *v);
    }
    svg.push_str("\">");
    svg.push_str(&body);
    svg.push_str("</svg>");
    Ok(Vectorized {
        svg,
        threshold,
        paths,
        preview_png,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Photo simulée : dégradé d'éclairage et trait sombre.
    fn photo(dir: &Path) -> std::path::PathBuf {
        let mut img = image::RgbImage::new(400, 200);
        for (x, y, p) in img.enumerate_pixels_mut() {
            let light = 140 + (x / 4) as u8; // de 140 à 240 : éclairage inégal
            let on_stroke = (y as i32 - 100 - ((x as f64 / 30.0).sin() * 30.0) as i32).abs() < 4
                && (40..360).contains(&x);
            let v = if on_stroke { 30 } else { light };
            *p = image::Rgb([v, v, v.saturating_add(5)]);
        }
        let path = dir.join("photo.png");
        img.save(&path).unwrap();
        path
    }

    #[test]
    fn photo_becomes_a_valid_vector_signature() {
        let dir = tempfile::tempdir().unwrap();
        let out = vectorize(&photo(dir.path()), &VectorizeOptions::default()).unwrap();
        // Le trait synthétique peut se scinder là où la pente est forte,
        // mais l'éclairage inégal ne doit créer aucun tracé parasite.
        assert!((1..=2).contains(&out.paths), "{}", out.svg);
        let art = crate::svg::parse(&out.svg).unwrap();
        assert!(
            art.view_box[2] > 300.0 && art.view_box[3] < 120.0,
            "{:?}",
            art.view_box
        );
    }

    #[test]
    fn blank_image_and_garbage_fail_cleanly() {
        let dir = tempfile::tempdir().unwrap();
        let blank = dir.path().join("blank.png");
        image::RgbImage::from_pixel(100, 100, image::Rgb([255, 255, 255]))
            .save(&blank)
            .unwrap();
        assert!(vectorize(
            &blank,
            &VectorizeOptions {
                threshold: Some(100),
                ..Default::default()
            }
        )
        .is_err());
        let junk = dir.path().join("junk.png");
        std::fs::write(&junk, b"pas une image").unwrap();
        assert!(vectorize(&junk, &VectorizeOptions::default()).is_err());
    }
}
