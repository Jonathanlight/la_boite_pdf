//! PDF → images : une image par page (PNG ou JPEG, résolution au choix),
//! ou extraction des images incorporées (dédoublonnées, en PNG).

use std::collections::HashSet;
use std::io::Cursor;

use image::DynamicImage;
use pdfium_render::prelude::*;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use super::common::stem;
use super::compress::encode_jpeg;
use crate::error::{Error, Result};
use crate::pages::PageSelection;
use crate::raster;
use crate::textlayer::load;
use crate::tool::{Category, InputFile, InputMode, Produced, RunContext, Tool, ToolMeta};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ImageFormat {
    Png,
    Jpg,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Mode {
    /// Une image par page.
    Render,
    /// Images incorporées dans le document.
    Extract,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct PdfToImagesOptions {
    pub mode: Mode,
    pub format: ImageFormat,
    /// Résolution du rendu, en points par pouce.
    pub dpi: u32,
    /// Qualité JPEG, de 1 à 100.
    pub quality: u8,
    pub pages: PageSelection,
}

impl Default for PdfToImagesOptions {
    fn default() -> Self {
        PdfToImagesOptions {
            mode: Mode::Render,
            format: ImageFormat::Png,
            dpi: 150,
            quality: 90,
            pages: PageSelection::All,
        }
    }
}

pub struct PdfToImages;

/// Côté le plus long d'une image rendue (protection mémoire).
const MAX_SIDE: f64 = 12_000.0;

fn encode(img: &DynamicImage, o: &PdfToImagesOptions) -> Result<(Vec<u8>, &'static str)> {
    match o.format {
        ImageFormat::Jpg => {
            let rgb = DynamicImage::ImageRgb8(img.to_rgb8());
            encode_jpeg(&rgb, f32::from(o.quality))
                .map(|b| (b, "jpg"))
                .ok_or_else(|| Error::Internal("encodage JPEG impossible".into()))
        }
        ImageFormat::Png => {
            let mut png = Vec::new();
            img.write_to(&mut Cursor::new(&mut png), image::ImageFormat::Png)
                .map_err(|e| Error::Internal(e.to_string()))?;
            Ok((png, "png"))
        }
    }
}

fn write(ctx: &RunContext<'_>, bytes: &[u8], ext: &str, file_name: String) -> Result<Produced> {
    let path = ctx.scratch.join(format!("{}.{ext}", uuid::Uuid::new_v4()));
    std::fs::write(&path, bytes).map_err(|e| Error::io(&path, e))?;
    Ok(Produced {
        path,
        file_name,
        warnings: vec![],
        report: None,
    })
}

/// Images d'un objet de page, en descendant dans les XObjects de formulaire.
fn collect_images(object: &PdfPageObject<'_>, out: &mut Vec<DynamicImage>, depth: u32) {
    if let Some(img) = object.as_image_object() {
        if let Ok(raw) = img.get_raw_image() {
            out.push(raw);
        }
    } else if let Some(form) = object.as_x_object_form_object() {
        if depth < 8 {
            for i in form.as_range() {
                if let Ok(child) = form.get(i) {
                    collect_images(&child, out, depth + 1);
                }
            }
        }
    }
}

impl Tool for PdfToImages {
    type Options = PdfToImagesOptions;

    fn meta(&self) -> ToolMeta {
        ToolMeta {
            id: "pdf_to_images",
            category: Category::Convert,
            input_mode: InputMode::PerFile,
            accepts: &["pdf"],
            default_suffix: "",
            path_options: &[],
        }
    }

    fn validate(&self, o: &PdfToImagesOptions) -> Result<()> {
        if !(36..=600).contains(&o.dpi) {
            return Err(Error::InvalidOptions(
                "résolution entre 36 et 600 ppp".into(),
            ));
        }
        if !(1..=100).contains(&o.quality) {
            return Err(Error::InvalidOptions("qualité JPEG entre 1 et 100".into()));
        }
        Ok(())
    }

    fn run(
        &self,
        inputs: &[InputFile],
        o: &PdfToImagesOptions,
        ctx: &RunContext<'_>,
    ) -> Result<Vec<Produced>> {
        let mut out = Vec::new();
        for input in inputs {
            let selected = o.pages.resolve(&crate::document::open(input)?.doc)?;
            let pdfium = raster::init(None)?;
            let doc = load(pdfium, input)?;
            let base = stem(&input.path);
            // Numéros alignés sur le nombre de pages du document : tri correct.
            let digits = doc.pages().len().to_string().len();
            let total = selected.len() as u64;
            let mut seen = HashSet::new();
            let mut count = 0usize;
            for (done, n) in selected.iter().enumerate() {
                ctx.cancel.check()?;
                let index = PdfPageIndex::try_from(n.saturating_sub(1)).map_err(|_| {
                    Error::PageOutOfRange {
                        page: *n,
                        count: u32::MAX,
                    }
                })?;
                let page = doc
                    .pages()
                    .get(index)
                    .map_err(|e| Error::Internal(e.to_string()))?;
                match o.mode {
                    Mode::Render => {
                        let scale = f64::from(o.dpi) / 72.0;
                        let (w, h) = (
                            f64::from(page.width().value) * scale,
                            f64::from(page.height().value) * scale,
                        );
                        let fit = (MAX_SIDE / w.max(h)).min(1.0);
                        let config = PdfRenderConfig::new()
                            .set_target_width((w * fit).round().max(1.0) as i32)
                            .set_maximum_height((h * fit).round().max(1.0) as i32);
                        let img = page
                            .render_with_config(&config)
                            .and_then(|b| b.as_image())
                            .map_err(|e| Error::Internal(e.to_string()))?;
                        let (bytes, ext) = encode(&img, o)?;
                        out.push(write(
                            ctx,
                            &bytes,
                            ext,
                            format!("{base}_page{n:0digits$}.{ext}"),
                        )?);
                    }
                    Mode::Extract => {
                        let mut images = Vec::new();
                        for object in page.objects().iter() {
                            collect_images(&object, &mut images, 0);
                        }
                        for img in images {
                            if img.width() < 8 || img.height() < 8 {
                                continue;
                            }
                            // Même image réutilisée (logo sur chaque page) : une seule fois.
                            if !seen.insert(Sha256::digest(img.as_bytes())) {
                                continue;
                            }
                            count += 1;
                            let (bytes, ext) = encode(&img, o)?;
                            out.push(write(
                                ctx,
                                &bytes,
                                ext,
                                format!("{base}_image{count:03}.{ext}"),
                            )?);
                        }
                    }
                }
                ctx.progress.report(done as u64 + 1, total);
            }
            if o.mode == Mode::Extract && count == 0 {
                return Err(Error::InvalidOptions(
                    "aucune image incorporée dans ce document".into(),
                ));
            }
        }
        Ok(out)
    }
}
