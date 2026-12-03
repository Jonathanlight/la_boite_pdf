//! Filigrane : texte ou image, à l'une des 9 positions ou en mosaïque,
//! avec transparence, rotation, plage de pages, au-dessus ou au-dessous du
//! contenu.

use std::path::PathBuf;

use lopdf::{dictionary, Document, Object, ObjectId, Stream};
use serde::{Deserialize, Serialize};

use super::common::{file_name, open_all, produce};
use super::page_numbers::{Anchor, StdFont};
use crate::content::{add_resources, append_over, free_name, prepend_under};
use crate::error::{Error, Result};
use crate::geometry::{page_geometry, Matrix};
use crate::pages::PageSelection;
use crate::svg::fmt_num;
use crate::tool::{Category, InputFile, InputMode, Produced, RunContext, Tool, ToolMeta};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Mark {
    Text {
        text: String,
        #[serde(default)]
        font: StdFont,
        size: f64,
        color: String,
    },
    /// Image PNG ou JPEG ; `width` en fraction de la largeur de la page.
    Image { path: PathBuf, width: f64 },
}

impl Default for Mark {
    fn default() -> Self {
        Mark::Text {
            text: "CONFIDENTIEL".into(),
            font: StdFont::HelveticaBold,
            size: 60.0,
            color: "#C0392B".into(),
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Placement {
    #[default]
    Single,
    Mosaic,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct WatermarkOptions {
    pub mark: Mark,
    pub position: Anchor,
    pub placement: Placement,
    /// 0 (invisible) à 1 (opaque).
    pub opacity: f64,
    /// Degrés, sens antihoraire comme sur un document posé.
    pub rotation: f64,
    pub pages: PageSelection,
    /// Sous le contenu de la page plutôt qu'au-dessus.
    pub below: bool,
}

impl Default for WatermarkOptions {
    fn default() -> Self {
        WatermarkOptions {
            mark: Mark::default(),
            position: Anchor::MiddleCenter,
            placement: Placement::Single,
            opacity: 0.3,
            rotation: 45.0,
            pages: PageSelection::All,
            below: false,
        }
    }
}

pub struct Watermark;

/// Dessine le motif dans son repère local (origine en haut à gauche).
type Draw = Box<dyn Fn(&mut Vec<u8>)>;

fn color(hex: &str) -> Result<[f64; 3]> {
    let h = hex.trim().trim_start_matches('#');
    let p = |i: usize| {
        h.get(i..i + 2)
            .and_then(|s| u8::from_str_radix(s, 16).ok())
            .map(|v| f64::from(v) / 255.0)
    };
    match (h.len(), p(0), p(2), p(4)) {
        (6, Some(r), Some(g), Some(b)) => Ok([r, g, b]),
        _ => Err(Error::InvalidOptions(format!("couleur invalide : {hex}"))),
    }
}

/// Image en XObject : JPEG transmis tel quel, sinon pixels RVB compressés
/// avec masque de transparence.
pub(crate) fn image_xobject(doc: &mut Document, path: &std::path::Path) -> Result<(ObjectId, f64)> {
    let bytes = std::fs::read(path).map_err(|e| Error::io(path, e))?;
    let format = image::guess_format(&bytes)
        .map_err(|e| Error::InvalidOptions(format!("image illisible : {e}")))?;
    let img = image::load_from_memory(&bytes)
        .map_err(|e| Error::InvalidOptions(format!("image illisible : {e}")))?;
    let (w, h) = (img.width(), img.height());
    if w == 0 || h == 0 || u64::from(w) * u64::from(h) > 60_000_000 {
        return Err(Error::InvalidOptions("image trop grande".into()));
    }
    let id = if format == image::ImageFormat::Jpeg && img.color().channel_count() == 3 {
        doc.add_object(Stream::new(
            dictionary! { "Type" => "XObject", "Subtype" => "Image", "Width" => i64::from(w), "Height" => i64::from(h),
                "ColorSpace" => "DeviceRGB", "BitsPerComponent" => 8, "Filter" => "DCTDecode" },
            bytes,
        ).with_compression(false))
    } else {
        let rgba = img.to_rgba8();
        let rgb: Vec<u8> = rgba.pixels().flat_map(|p| [p[0], p[1], p[2]]).collect();
        let alpha: Vec<u8> = rgba.pixels().map(|p| p[3]).collect();
        let mut dict = dictionary! { "Type" => "XObject", "Subtype" => "Image", "Width" => i64::from(w), "Height" => i64::from(h),
        "ColorSpace" => "DeviceRGB", "BitsPerComponent" => 8 };
        if alpha.iter().any(|a| *a != 255) {
            let mut mask = Stream::new(
                dictionary! { "Type" => "XObject", "Subtype" => "Image", "Width" => i64::from(w), "Height" => i64::from(h),
                "ColorSpace" => "DeviceGray", "BitsPerComponent" => 8 },
                alpha,
            );
            let _ = mask.compress();
            dict.set("SMask", doc.add_object(mask));
        }
        let mut s = Stream::new(dict, rgb);
        let _ = s.compress();
        doc.add_object(s)
    };
    Ok((id, f64::from(h) / f64::from(w)))
}

fn literal(bytes: &[u8]) -> Vec<u8> {
    let mut out = vec![b'('];
    for &b in bytes {
        if matches!(b, b'(' | b')' | b'\\') {
            out.push(b'\\');
        }
        out.push(b);
    }
    out.push(b')');
    out
}

fn num(out: &mut Vec<u8>, v: f64) {
    let mut s = String::new();
    fmt_num(&mut s, v);
    s.push(' ');
    out.extend_from_slice(s.as_bytes());
}

impl Tool for Watermark {
    type Options = WatermarkOptions;

    fn meta(&self) -> ToolMeta {
        ToolMeta {
            id: "watermark",
            category: Category::Edit,
            input_mode: InputMode::PerFile,
            accepts: super::images_to_pdf::PDF_OR_IMAGES,
            default_suffix: "_filigrane",
            path_options: &["mark.path"],
        }
    }

    fn validate(&self, o: &WatermarkOptions) -> Result<()> {
        if !(0.0..=1.0).contains(&o.opacity) || !o.rotation.is_finite() {
            return Err(Error::InvalidOptions("opacité entre 0 et 1".into()));
        }
        match &o.mark {
            Mark::Text {
                text,
                size,
                color: c,
                ..
            } => {
                color(c)?;
                if text.trim().is_empty()
                    || text.chars().count() > 200
                    || !(4.0..=400.0).contains(size)
                {
                    return Err(Error::InvalidOptions(
                        "texte vide ou taille hors limites (4 à 400 pt)".into(),
                    ));
                }
            }
            Mark::Image { width, .. } => {
                if !(0.02..=1.0).contains(width) {
                    return Err(Error::InvalidOptions(
                        "largeur d'image entre 2 % et 100 % de la page".into(),
                    ));
                }
            }
        }
        Ok(())
    }

    fn run(
        &self,
        inputs: &[InputFile],
        o: &WatermarkOptions,
        ctx: &RunContext<'_>,
    ) -> Result<Vec<Produced>> {
        let mut out = Vec::new();
        for input in inputs {
            let (mut docs, warnings) = open_all(std::slice::from_ref(input))?;
            let doc = &mut docs[0];
            let gs = doc.add_object(dictionary! { "Type" => "ExtGState", "ca" => Object::Real(o.opacity as f32), "CA" => Object::Real(o.opacity as f32) });
            // Ressource partagée par toutes les pages : police ou image.
            let (resource, category, aspect) = match &o.mark {
                Mark::Text { font, .. } => {
                    let f = doc.add_object(dictionary! { "Type" => "Font", "Subtype" => "Type1", "BaseFont" => font_name(*font), "Encoding" => "WinAnsiEncoding" });
                    (f, &b"Font"[..], 0.0)
                }
                Mark::Image { path, .. } => {
                    let (id, aspect) = image_xobject(doc, path)?;
                    (id, &b"XObject"[..], aspect)
                }
            };
            let selected = o.pages.resolve(doc)?;
            let pages = doc.get_pages();
            for (i, n) in selected.iter().enumerate() {
                ctx.cancel.check()?;
                let Some(&page) = pages.get(n) else { continue };
                let g = page_geometry(doc, page);
                let res_name = free_name(doc, page, category, "LbpWm");
                let gs_name = free_name(doc, page, b"ExtGState", "LbpWmGs");
                add_resources(
                    doc,
                    page,
                    category,
                    &[(res_name.clone(), Object::Reference(resource))],
                )?;
                add_resources(
                    doc,
                    page,
                    b"ExtGState",
                    &[(gs_name.clone(), Object::Reference(gs))],
                )?;

                // Dimensions du motif (axe y vers le bas, origine en haut à gauche).
                let (mw, mh, draw): (f64, f64, Draw) = match &o.mark {
                    Mark::Text {
                        text,
                        font,
                        size,
                        color: c,
                    } => {
                        let bytes = crate::tools::sign::win_ansi(text);
                        let w = font.width(&bytes, *size);
                        let [r, gg, b] = color(c)?;
                        let size = *size;
                        let name = res_name.clone();
                        (
                            w,
                            size * 0.72,
                            Box::new(move |buf: &mut Vec<u8>| {
                                for v in [r, gg, b] {
                                    num(buf, v);
                                }
                                buf.extend_from_slice(b"rg\nBT\n/");
                                buf.extend_from_slice(name.as_bytes());
                                buf.push(b' ');
                                num(buf, size);
                                // Glyphes à l'endroit dans un repère y vers le bas.
                                buf.extend_from_slice(b"Tf\n1 0 0 -1 0 ");
                                num(buf, size * 0.72);
                                buf.extend_from_slice(b"Tm\n");
                                buf.extend_from_slice(&literal(&bytes));
                                buf.extend_from_slice(b" Tj\nET\n");
                            }),
                        )
                    }
                    Mark::Image { width, .. } => {
                        let w = width * g.width;
                        let h = w * aspect;
                        let name = res_name.clone();
                        (
                            w,
                            h,
                            Box::new(move |buf: &mut Vec<u8>| {
                                // L'image occupe le carré unité : on la met à
                                // l'échelle et on la retourne (axe y vers le bas).
                                num(buf, w);
                                buf.extend_from_slice(b"0 0 ");
                                num(buf, -h);
                                buf.extend_from_slice(b"0 ");
                                num(buf, h);
                                buf.extend_from_slice(b"cm\n/");
                                buf.extend_from_slice(name.as_bytes());
                                buf.extend_from_slice(b" Do\n");
                            }),
                        )
                    }
                };

                // Centres des motifs à dessiner.
                let centers: Vec<(f64, f64)> = match o.placement {
                    Placement::Mosaic => {
                        let step_x = mw * 1.6 + 40.0;
                        let step_y = (mh * 3.0 + 60.0).max(mw * 0.6);
                        let mut c = Vec::new();
                        let mut y = step_y / 2.0;
                        let mut row = 0;
                        while y < g.height + step_y {
                            let shift = if row % 2 == 0 { 0.0 } else { step_x / 2.0 };
                            let mut x = shift;
                            while x < g.width + step_x {
                                c.push((x, y));
                                x += step_x;
                            }
                            y += step_y;
                            row += 1;
                        }
                        c
                    }
                    Placement::Single => {
                        let m = 36.0;
                        use Anchor::*;
                        let x = match o.position {
                            TopLeft | MiddleLeft | BottomLeft => m + mw / 2.0,
                            TopCenter | MiddleCenter | BottomCenter => g.width / 2.0,
                            _ => g.width - m - mw / 2.0,
                        };
                        let y = match o.position {
                            TopLeft | TopCenter | TopRight => m + mh / 2.0,
                            MiddleLeft | MiddleCenter | MiddleRight => g.height / 2.0,
                            _ => g.height - m - mh / 2.0,
                        };
                        vec![(x, y)]
                    }
                };

                let mut ops: Vec<u8> = Vec::new();
                ops.extend_from_slice(b"q\n");
                for v in g.display_to_user.0 {
                    num(&mut ops, v);
                }
                ops.extend_from_slice(b"cm\n/");
                ops.extend_from_slice(gs_name.as_bytes());
                ops.extend_from_slice(b" gs\n");
                for (cx, cy) in centers {
                    // Rotation antihoraire à l'écran (axe y vers le bas).
                    let m = Matrix::translate(-mw / 2.0, -mh / 2.0)
                        .then(Matrix::rotate(-o.rotation))
                        .then(Matrix::translate(cx, cy));
                    ops.extend_from_slice(b"q\n");
                    for v in m.0 {
                        num(&mut ops, v);
                    }
                    ops.extend_from_slice(b"cm\n");
                    draw(&mut ops);
                    ops.extend_from_slice(b"Q\n");
                }
                ops.extend_from_slice(b"Q\n");
                if o.below {
                    prepend_under(doc, page, &ops)?;
                } else {
                    append_over(doc, page, &ops)?;
                }
                ctx.progress.report(i as u64 + 1, selected.len() as u64);
            }
            out.push(produce(doc, ctx, file_name(&input.path), warnings)?);
        }
        Ok(out)
    }
}

fn font_name(f: StdFont) -> &'static str {
    match f {
        StdFont::Helvetica => "Helvetica",
        StdFont::HelveticaBold => "Helvetica-Bold",
        StdFont::Times => "Times-Roman",
        StdFont::TimesBold => "Times-Bold",
        StdFont::Courier => "Courier",
    }
}
