//! Numériser : photos ou images de documents → PDF, après recadrage,
//! redressement et filtre (voir `crate::scan`). Les images viennent d'un
//! import ou du téléphone (mode « depuis le mobile » de l'app).

use image::DynamicImage;
use serde::{Deserialize, Serialize};

use super::compress::encode_jpeg;
use super::images_to_pdf::{load_image, ImagesToPdf, ImagesToPdfOptions, PageSize};
use crate::error::{Error, Result};
use crate::scan::{enhance, Enhance, ScanMode};
use crate::tool::{Category, InputFile, InputMode, Produced, RunContext, Tool, ToolMeta};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct ScanOptions {
    pub enhance: Enhance,
    pub page_size: PageSize,
}

impl Default for ScanOptions {
    fn default() -> Self {
        ScanOptions {
            enhance: Enhance::default(),
            page_size: PageSize::A4,
        }
    }
}

pub struct Scan;

/// Image traitée, encodée pour le PDF (JPEG, ou PNG en noir et blanc).
pub fn processed(path: &std::path::Path, o: &Enhance) -> Result<(Vec<u8>, &'static str)> {
    let (_, _, img) = load_image(path)?;
    let out = enhance(img, o);
    if o.mode == ScanMode::BlackWhite {
        let mut png = Vec::new();
        out.write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
            .map_err(|e| Error::Internal(e.to_string()))?;
        return Ok((png, "png"));
    }
    let rgb = DynamicImage::ImageRgb8(out.to_rgb8());
    encode_jpeg(&rgb, 82.0)
        .map(|j| (j, "jpg"))
        .ok_or_else(|| Error::Internal("encodage JPEG impossible".into()))
}

/// Aperçu (PNG, 900 px au plus) d'une page après traitements. Calculé
/// sur une copie réduite : rapide, et proche du résultat final.
pub fn preview(path: &std::path::Path, o: &Enhance) -> Result<Vec<u8>> {
    let (_, _, img) = load_image(path)?;
    let out = enhance(img.thumbnail(1400, 1400), o).thumbnail(900, 900);
    let mut png = Vec::new();
    out.write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
        .map_err(|e| Error::Internal(e.to_string()))?;
    Ok(png)
}

impl Tool for Scan {
    type Options = ScanOptions;

    fn meta(&self) -> ToolMeta {
        ToolMeta {
            id: "scan",
            category: Category::Organize,
            input_mode: InputMode::All,
            accepts: &["jpg", "jpeg", "png", "webp", "tif", "tiff", "heic", "heif"],
            default_suffix: "",
            path_options: &[],
        }
    }

    fn run(
        &self,
        inputs: &[InputFile],
        o: &ScanOptions,
        ctx: &RunContext<'_>,
    ) -> Result<Vec<Produced>> {
        let total = inputs.len() as u64 + 1;
        let mut pages = Vec::with_capacity(inputs.len());
        for (i, input) in inputs.iter().enumerate() {
            ctx.cancel.check()?;
            let (bytes, ext) = processed(&input.path, &o.enhance)?;
            let path = ctx.scratch.join(format!("scan-{i:04}.{ext}"));
            std::fs::write(&path, bytes).map_err(|e| Error::io(&path, e))?;
            pages.push(InputFile::new(path));
            ctx.progress.report(i as u64 + 1, total);
        }
        let opts = ImagesToPdfOptions {
            page_size: o.page_size,
            margin: 0.0,
            single: true,
            ..Default::default()
        };
        let mut out = ImagesToPdf.run(&pages, &opts, ctx)?;
        for p in &mut out {
            p.file_name = "numerisation.pdf".into();
        }
        ctx.progress.report(total, total);
        Ok(out)
    }
}
