//! Amélioration d'une photo de document : recadrage sur la feuille,
//! redressement, puis couleur, niveaux de gris ou noir et blanc.
//!
//! Hypothèses : une feuille claire sur un fond plus sombre, peu inclinée
//! (±10°). La correction de perspective (photo prise de biais) n'est pas
//! faite.

use image::{DynamicImage, GrayImage, ImageBuffer, Luma, Rgb, RgbImage};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ScanMode {
    /// Couleurs, contraste étiré.
    Color,
    Gray,
    /// Seuil adaptatif : aspect « photocopie », fichiers légers.
    BlackWhite,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Enhance {
    pub crop: bool,
    pub deskew: bool,
    pub mode: ScanMode,
}

impl Default for Enhance {
    fn default() -> Self {
        Enhance {
            crop: true,
            deskew: true,
            mode: ScanMode::Gray,
        }
    }
}

fn analysis_copy(img: &DynamicImage, max: u32) -> (GrayImage, f64) {
    let scale = f64::from(max) / f64::from(img.width().max(img.height()).max(1));
    if scale >= 1.0 {
        (img.to_luma8(), 1.0)
    } else {
        let w = (f64::from(img.width()) * scale).round().max(1.0) as u32;
        let h = (f64::from(img.height()) * scale).round().max(1.0) as u32;
        (
            image::imageops::resize(&img.to_luma8(), w, h, image::imageops::FilterType::Triangle),
            scale,
        )
    }
}

/// Seuil d'Otsu d'une image en niveaux de gris.
fn otsu(g: &GrayImage) -> u8 {
    let mut hist = [0u64; 256];
    for p in g.pixels() {
        hist[usize::from(p[0])] += 1;
    }
    let total: u64 = hist.iter().sum();
    let sum: f64 = hist
        .iter()
        .enumerate()
        .map(|(i, n)| i as f64 * *n as f64)
        .sum();
    let (mut sum_b, mut w_b, mut best, mut threshold) = (0.0, 0u64, 0.0, 128u8);
    for (t, n) in hist.iter().enumerate() {
        w_b += n;
        if w_b == 0 {
            continue;
        }
        let w_f = total - w_b;
        if w_f == 0 {
            break;
        }
        sum_b += t as f64 * *n as f64;
        let (m_b, m_f) = (sum_b / w_b as f64, (sum - sum_b) / w_f as f64);
        let between = w_b as f64 * w_f as f64 * (m_b - m_f).powi(2);
        if between > best {
            best = between;
            threshold = u8::try_from(t).unwrap_or(128);
        }
    }
    threshold
}

/// Rectangle de la feuille (plus grande zone claire connexe), en pixels de
/// l'image d'origine. `None` si la feuille occupe déjà presque tout.
pub fn page_bounds(img: &DynamicImage) -> Option<[u32; 4]> {
    let (g, scale) = analysis_copy(img, 400);
    let t = otsu(&g);
    let (w, h) = g.dimensions();
    let bright = |x: u32, y: u32| g.get_pixel(x, y)[0] > t;
    let mut label = vec![0u32; (w * h) as usize];
    let mut best: (u64, [u32; 4]) = (0, [0; 4]);
    let mut next = 0;
    for sy in 0..h {
        for sx in 0..w {
            if label[(sy * w + sx) as usize] != 0 || !bright(sx, sy) {
                continue;
            }
            next += 1;
            let mut stack = vec![(sx, sy)];
            label[(sy * w + sx) as usize] = next;
            let (mut area, mut b) = (0u64, [sx, sy, sx, sy]);
            while let Some((x, y)) = stack.pop() {
                area += 1;
                b = [b[0].min(x), b[1].min(y), b[2].max(x), b[3].max(y)];
                for (dx, dy) in [(-1i64, 0i64), (1, 0), (0, -1), (0, 1)] {
                    let (nx, ny) = (i64::from(x) + dx, i64::from(y) + dy);
                    if nx < 0 || ny < 0 || nx >= i64::from(w) || ny >= i64::from(h) {
                        continue;
                    }
                    let (nx, ny) = (nx as u32, ny as u32);
                    let k = (ny * w + nx) as usize;
                    if label[k] == 0 && bright(nx, ny) {
                        label[k] = next;
                        stack.push((nx, ny));
                    }
                }
            }
            if area > best.0 {
                best = (area, b);
            }
        }
    }
    let total = u64::from(w) * u64::from(h);
    let b = best.1;
    let box_area = u64::from(b[2] - b[0] + 1) * u64::from(b[3] - b[1] + 1);
    if best.0 * 5 < total || box_area * 100 > total * 97 {
        return None;
    }
    let up = |v: u32| (f64::from(v) / scale).round() as u32;
    Some([
        up(b[0]).min(img.width() - 1),
        up(b[1]).min(img.height() - 1),
        up(b[2] + 1).min(img.width()),
        up(b[3] + 1).min(img.height()),
    ])
}

/// Angle d'inclinaison du texte (degrés, sens trigonométrique), par la
/// méthode des profils de projection : les lignes de texte bien
/// horizontales donnent le profil le plus contrasté.
pub fn skew_angle(img: &DynamicImage) -> f64 {
    let (g, _) = analysis_copy(img, 900);
    let t = otsu(&g);
    let dark: Vec<(f64, f64)> = g
        .enumerate_pixels()
        .filter(|(_, _, p)| p[0] < t)
        .map(|(x, y, _)| (f64::from(x), f64::from(y)))
        .collect();
    if dark.len() < 200 {
        return 0.0;
    }
    let h = f64::from(g.height());
    let score = |deg: f64| {
        let (s, c) = deg.to_radians().sin_cos();
        let mut bins = vec![0u32; (h * 1.5) as usize + 2];
        for (x, y) in &dark {
            let r = y * c - x * s + h * 0.25;
            if let Some(b) = bins.get_mut(r.max(0.0) as usize) {
                *b += 1;
            }
        }
        bins.iter().map(|v| f64::from(*v).powi(2)).sum::<f64>()
    };
    let (mut best, mut best_score) = (0.0, score(0.0));
    let mut a = -10.0;
    while a <= 10.0 {
        let sc = score(a);
        if sc > best_score {
            (best, best_score) = (a, sc);
        }
        a += 0.5;
    }
    // Affinage autour du meilleur angle.
    let mut a = best - 0.5;
    while a <= best + 0.5 {
        let sc = score(a);
        if sc > best_score {
            (best, best_score) = (a, sc);
        }
        a += 0.1;
    }
    best
}

/// Rotation (degrés) autour du centre, fond blanc, interpolation bilinéaire.
fn rotate(img: &RgbImage, deg: f64) -> RgbImage {
    let (w, h) = img.dimensions();
    let (s, c) = deg.to_radians().sin_cos();
    let (cx, cy) = (f64::from(w) / 2.0, f64::from(h) / 2.0);
    ImageBuffer::from_fn(w, h, |x, y| {
        let (dx, dy) = (f64::from(x) - cx, f64::from(y) - cy);
        let (sx, sy) = (c * dx - s * dy + cx, s * dx + c * dy + cy);
        if sx < 0.0 || sy < 0.0 || sx >= f64::from(w - 1) || sy >= f64::from(h - 1) {
            return Rgb([255, 255, 255]);
        }
        let (x0, y0) = (sx.floor() as u32, sy.floor() as u32);
        let (fx, fy) = (sx - f64::from(x0), sy - f64::from(y0));
        let px = |xx, yy| img.get_pixel(xx, yy).0.map(f64::from);
        let (a, b, cc, d) = (
            px(x0, y0),
            px(x0 + 1, y0),
            px(x0, y0 + 1),
            px(x0 + 1, y0 + 1),
        );
        let mut out = [0u8; 3];
        for i in 0..3 {
            let v = a[i] * (1.0 - fx) * (1.0 - fy)
                + b[i] * fx * (1.0 - fy)
                + cc[i] * (1.0 - fx) * fy
                + d[i] * fx * fy;
            out[i] = v.round().clamp(0.0, 255.0) as u8;
        }
        Rgb(out)
    })
}

/// Contraste étiré (2 % des pixels saturés de chaque côté).
fn stretch(g: &GrayImage) -> (u8, u8) {
    let mut hist = [0u64; 256];
    for p in g.pixels() {
        hist[usize::from(p[0])] += 1;
    }
    let total: u64 = hist.iter().sum();
    let cut = total / 50;
    let (mut lo, mut acc) = (0usize, 0u64);
    while lo < 255 && acc + hist[lo] <= cut {
        acc += hist[lo];
        lo += 1;
    }
    let (mut hi, mut acc) = (255usize, 0u64);
    while hi > 0 && acc + hist[hi] <= cut {
        acc += hist[hi];
        hi -= 1;
    }
    (
        u8::try_from(lo).unwrap_or(0),
        u8::try_from(hi.max(lo + 1)).unwrap_or(255),
    )
}

/// Noir et blanc par seuil adaptatif (moyenne locale, images intégrales) :
/// robuste aux ombres et à l'éclairage inégal.
fn adaptive_bw(g: &GrayImage) -> GrayImage {
    let (w, h) = g.dimensions();
    let (wu, hu) = (w as usize, h as usize);
    let mut integral = vec![0u64; (wu + 1) * (hu + 1)];
    for y in 0..hu {
        let mut row = 0u64;
        for x in 0..wu {
            row += u64::from(g.get_pixel(x as u32, y as u32)[0]);
            integral[(y + 1) * (wu + 1) + x + 1] = integral[y * (wu + 1) + x + 1] + row;
        }
    }
    let r = (w.max(h) / 40).max(8) as usize;
    ImageBuffer::from_fn(w, h, |x, y| {
        let (x, y) = (x as usize, y as usize);
        let (x0, y0, x1, y1) = (
            x.saturating_sub(r),
            y.saturating_sub(r),
            (x + r + 1).min(wu),
            (y + r + 1).min(hu),
        );
        let sum = integral[y1 * (wu + 1) + x1] + integral[y0 * (wu + 1) + x0]
            - integral[y0 * (wu + 1) + x1]
            - integral[y1 * (wu + 1) + x0];
        let mean = sum as f64 / ((x1 - x0) * (y1 - y0)) as f64;
        let v = f64::from(g.get_pixel(x as u32, y as u32)[0]);
        Luma([if v < mean * 0.85 { 0 } else { 255 }])
    })
}

/// Applique les traitements demandés.
pub fn enhance(img: DynamicImage, o: &Enhance) -> DynamicImage {
    let mut img = img;
    if o.crop {
        if let Some([x0, y0, x1, y1]) = page_bounds(&img) {
            img = img.crop_imm(x0, y0, x1 - x0, y1 - y0);
        }
    }
    if o.deskew {
        let angle = skew_angle(&img);
        if angle.abs() >= 0.2 {
            img = DynamicImage::ImageRgb8(rotate(&img.to_rgb8(), angle));
        }
    }
    match o.mode {
        ScanMode::Color => {
            let (lo, hi) = stretch(&img.to_luma8());
            let k = 255.0 / f64::from(hi - lo).max(1.0);
            let mut rgb = img.to_rgb8();
            for p in rgb.pixels_mut() {
                for c in &mut p.0 {
                    *c = ((f64::from(*c) - f64::from(lo)) * k)
                        .round()
                        .clamp(0.0, 255.0) as u8;
                }
            }
            DynamicImage::ImageRgb8(rgb)
        }
        ScanMode::Gray => {
            let mut g = img.to_luma8();
            let (lo, hi) = stretch(&g);
            let k = 255.0 / f64::from(hi - lo).max(1.0);
            for p in g.pixels_mut() {
                p[0] = ((f64::from(p[0]) - f64::from(lo)) * k)
                    .round()
                    .clamp(0.0, 255.0) as u8;
            }
            DynamicImage::ImageLuma8(g)
        }
        ScanMode::BlackWhite => DynamicImage::ImageLuma8(adaptive_bw(&img.to_luma8())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Feuille claire inclinée de 4° portant des lignes « de texte », sur
    /// un fond sombre.
    fn photo(angle: f64) -> DynamicImage {
        let (w, h) = (900u32, 1200u32);
        let mut page = RgbImage::from_pixel(600, 800, Rgb([245, 245, 240]));
        for line in 0..20 {
            let y = 80 + line * 32;
            for x in 70..530 {
                for dy in 0..6 {
                    page.put_pixel(x, y + dy, Rgb([30, 30, 30]));
                }
            }
        }
        let page = rotate(&page, angle);
        let mut img = RgbImage::from_pixel(w, h, Rgb([60, 50, 40]));
        image::imageops::overlay(&mut img, &page, 150, 200);
        // Coins de la feuille hors rotation : on remet le fond sombre.
        for (x, y, p) in img.enumerate_pixels_mut() {
            let inside = (150..750).contains(&x) && (200..1000).contains(&y);
            if !inside {
                *p = Rgb([60, 50, 40]);
            }
        }
        DynamicImage::ImageRgb8(img)
    }

    #[test]
    fn finds_the_sheet_and_its_skew() {
        let img = photo(4.0);
        let b = page_bounds(&img).unwrap();
        assert!(
            (b[0] as i64 - 150).abs() < 12 && (b[1] as i64 - 200).abs() < 12,
            "{b:?}"
        );
        assert!(
            (b[2] as i64 - 750).abs() < 12 && (b[3] as i64 - 1000).abs() < 12,
            "{b:?}"
        );
        let cropped = img.crop_imm(b[0], b[1], b[2] - b[0], b[3] - b[1]);
        let a = skew_angle(&cropped);
        assert!((a.abs() - 4.0).abs() < 0.4, "{a}");
        assert!(skew_angle(&photo(0.0).crop_imm(150, 200, 600, 800)).abs() < 0.3);
        // Après correction, le texte est horizontal.
        let fixed = enhance(
            photo(4.0),
            &Enhance {
                crop: true,
                deskew: true,
                mode: ScanMode::Gray,
            },
        );
        assert!(skew_angle(&fixed).abs() < 0.5, "{}", skew_angle(&fixed));
    }

    #[test]
    fn black_and_white_keeps_text_and_whitens_paper() {
        let out = enhance(
            photo(0.0),
            &Enhance {
                crop: true,
                deskew: true,
                mode: ScanMode::BlackWhite,
            },
        )
        .to_luma8();
        let black = out.pixels().filter(|p| p[0] == 0).count() as f64
            / f64::from(out.width() * out.height());
        assert!(black > 0.05 && black < 0.4, "{black}");
        assert!(out.pixels().all(|p| p[0] == 0 || p[0] == 255));
    }
}
