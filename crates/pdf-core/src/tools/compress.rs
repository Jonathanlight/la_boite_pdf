//! Compresser : trois niveaux. Recodage JPEG des images (mozjpeg), avec
//! réduction de définition au-delà d'une taille maximale ; déduplication
//! des flux identiques ; suppression des objets inutilisés ; recompression
//! des flux et regroupement en flux d'objets (qpdf).

use std::collections::HashMap;

use image::{DynamicImage, GrayImage, RgbImage};
use lopdf::{Document, Object, ObjectId, Stream};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use super::common::{file_name, open_all, scratch_pdf};
use crate::document;
use crate::error::{Error, Result};
use crate::qpdf;
use crate::tool::{Category, InputFile, InputMode, Produced, RunContext, Tool, ToolMeta};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Level {
    Extreme,
    #[default]
    Recommended,
    Low,
}

impl Level {
    /// Plus grand côté conservé (pixels) et qualité JPEG.
    fn params(self) -> (u32, f32) {
        match self {
            Level::Extreme => (1200, 45.0),
            Level::Recommended => (2000, 68.0),
            Level::Low => (3000, 82.0),
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct CompressOptions {
    pub level: Level,
}

#[derive(Debug, Clone, Serialize)]
pub struct CompressReport {
    pub size_before: u64,
    pub size_after: u64,
    /// Pourcentage gagné (0 si le fichier n'a pas pu être réduit).
    pub saved_percent: f64,
    pub images_recompressed: usize,
    pub duplicates_removed: usize,
    /// La passe qpdf (flux d'objets) a été faite.
    pub structure_optimized: bool,
}

pub struct Compress;

fn name_of(dict: &lopdf::Dictionary, key: &[u8]) -> Option<Vec<u8>> {
    dict.get(key)
        .and_then(Object::as_name)
        .ok()
        .map(<[u8]>::to_vec)
}

/// Filtres d'un flux (nom seul ou tableau).
fn filters(dict: &lopdf::Dictionary) -> Vec<Vec<u8>> {
    match dict.get(b"Filter") {
        Ok(Object::Name(n)) => vec![n.clone()],
        Ok(Object::Array(a)) => a
            .iter()
            .filter_map(|o| o.as_name().ok().map(<[u8]>::to_vec))
            .collect(),
        _ => vec![],
    }
}

/// Nombre de composantes de l'espace colorimétrique, si l'image peut être
/// recodée sans perte de sens (RVB ou gris, éventuellement ICC).
fn components(doc: &Document, cs: &Object) -> Option<u8> {
    let resolved = match cs {
        Object::Reference(id) => doc.get_object(*id).ok()?,
        other => other,
    };
    match resolved {
        Object::Name(n) if n == b"DeviceRGB" => Some(3),
        Object::Name(n) if n == b"DeviceGray" => Some(1),
        Object::Array(a) if a.first().and_then(|o| o.as_name().ok()) == Some(b"ICCBased") => {
            let stream = a
                .get(1)?
                .as_reference()
                .ok()
                .and_then(|id| doc.get_object(id).ok())?
                .as_stream()
                .ok()?;
            match stream.dict.get(b"N").and_then(Object::as_i64).ok()? {
                3 => Some(3),
                1 => Some(1),
                _ => None,
            }
        }
        _ => None,
    }
}

pub(crate) fn encode_jpeg(img: &DynamicImage, quality: f32) -> Option<Vec<u8>> {
    let (cs, data, w, h) = match img {
        DynamicImage::ImageLuma8(g) => (
            mozjpeg::ColorSpace::JCS_GRAYSCALE,
            g.as_raw().clone(),
            g.width(),
            g.height(),
        ),
        other => {
            let rgb = other.to_rgb8();
            let (w, h) = rgb.dimensions();
            (mozjpeg::ColorSpace::JCS_RGB, rgb.into_raw(), w, h)
        }
    };
    let mut comp = mozjpeg::Compress::new(cs);
    comp.set_size(w as usize, h as usize);
    comp.set_quality(quality);
    comp.set_progressive_mode();
    let mut started = comp.start_compress(Vec::new()).ok()?;
    started.write_scanlines(&data).ok()?;
    started.finish().ok()
}

/// Recode une image si cela la rend plus légère. Renvoie vrai si modifiée.
fn recompress_image(doc: &Document, stream: &mut Stream, max_side: u32, quality: f32) -> bool {
    let dict = &stream.dict;
    if dict
        .get(b"ImageMask")
        .and_then(Object::as_bool)
        .unwrap_or(false)
        || dict.get(b"BitsPerComponent").and_then(Object::as_i64).ok() != Some(8)
        || dict.get(b"Decode").is_ok()
        || dict.get(b"SMaskInData").is_ok()
    {
        return false;
    }
    let Some(n) = dict
        .get(b"ColorSpace")
        .ok()
        .and_then(|cs| components(doc, cs))
    else {
        return false;
    };
    let (Ok(w), Ok(h)) = (
        dict.get(b"Width").and_then(Object::as_i64),
        dict.get(b"Height").and_then(Object::as_i64),
    ) else {
        return false;
    };
    let (Ok(w), Ok(h)) = (u32::try_from(w), u32::try_from(h)) else {
        return false;
    };
    if w == 0 || h == 0 || u64::from(w) * u64::from(h) > 80_000_000 {
        return false;
    }
    let f = filters(dict);
    let is = |name: &[u8]| f.len() == 1 && f[0] == name;
    let decoded = if is(b"DCTDecode") {
        match image::load_from_memory_with_format(&stream.content, image::ImageFormat::Jpeg) {
            Ok(i) => i,
            Err(_) => return false,
        }
    } else if f.is_empty() || is(b"FlateDecode") {
        let raw = if f.is_empty() {
            stream.content.clone()
        } else {
            match stream.decompressed_content() {
                Ok(r) => r,
                Err(_) => return false,
            }
        };
        let expected = w as usize * h as usize * usize::from(n);
        if raw.len() < expected {
            return false;
        }
        let raw = raw[..expected].to_vec();
        let img = if n == 3 {
            RgbImage::from_raw(w, h, raw).map(DynamicImage::ImageRgb8)
        } else {
            GrayImage::from_raw(w, h, raw).map(DynamicImage::ImageLuma8)
        };
        match img {
            Some(i) => i,
            None => return false,
        }
    } else {
        // JPEG 2000, JBIG2, CCITT… : laissés tels quels.
        return false;
    };
    let scaled = if w.max(h) > max_side {
        decoded.resize(max_side, max_side, image::imageops::FilterType::Lanczos3)
    } else {
        decoded
    };
    let Some(jpeg) = encode_jpeg(&scaled, quality) else {
        return false;
    };
    // Gain d'au moins 5 %, sinon on garde l'original.
    if jpeg.len() as f64 > stream.content.len() as f64 * 0.95 {
        return false;
    }
    let (nw, nh) = (scaled.width(), scaled.height());
    stream
        .dict
        .set("Filter", Object::Name(b"DCTDecode".to_vec()));
    stream.dict.remove(b"DecodeParms");
    stream.dict.set("Width", i64::from(nw));
    stream.dict.set("Height", i64::from(nh));
    stream.dict.set("BitsPerComponent", 8);
    stream.set_content(jpeg);
    stream.allows_compression = false;
    true
}

/// Remplace les flux identiques par un seul exemplaire.
fn dedupe(doc: &mut Document) -> usize {
    let mut canonical: HashMap<[u8; 32], ObjectId> = HashMap::new();
    let mut replace: HashMap<ObjectId, ObjectId> = HashMap::new();
    for (id, obj) in &doc.objects {
        let Object::Stream(s) = obj else { continue };
        let mut h = Sha256::new();
        let mut dict = s.dict.clone();
        dict.remove(b"Length");
        h.update(format!("{:?}", dict).as_bytes());
        h.update(&s.content);
        let key: [u8; 32] = h.finalize().into();
        match canonical.get(&key) {
            Some(first) => {
                replace.insert(*id, *first);
            }
            None => {
                canonical.insert(key, *id);
            }
        }
    }
    if replace.is_empty() {
        return 0;
    }
    fn fix(o: &mut Object, map: &HashMap<ObjectId, ObjectId>) {
        match o {
            Object::Reference(r) => {
                if let Some(n) = map.get(r) {
                    *r = *n;
                }
            }
            Object::Array(a) => a.iter_mut().for_each(|x| fix(x, map)),
            Object::Dictionary(d) => d.iter_mut().for_each(|(_, v)| fix(v, map)),
            Object::Stream(s) => s.dict.iter_mut().for_each(|(_, v)| fix(v, map)),
            _ => {}
        }
    }
    for obj in doc.objects.values_mut() {
        fix(obj, &replace);
    }
    for v in doc.trailer.iter_mut() {
        fix(v.1, &replace);
    }
    replace.len()
}

impl Tool for Compress {
    type Options = CompressOptions;

    fn meta(&self) -> ToolMeta {
        ToolMeta {
            id: "compress",
            category: Category::Optimize,
            input_mode: InputMode::PerFile,
            accepts: super::images_to_pdf::PDF_OR_IMAGES,
            default_suffix: "_compresse",
            path_options: &[],
        }
    }

    fn run(
        &self,
        inputs: &[InputFile],
        o: &CompressOptions,
        ctx: &RunContext<'_>,
    ) -> Result<Vec<Produced>> {
        let (max_side, quality) = o.level.params();
        let mut out = Vec::new();
        for input in inputs {
            let size_before = std::fs::metadata(&input.path)
                .map_err(|e| Error::io(&input.path, e))?
                .len();
            let (mut docs, warnings) = open_all(std::slice::from_ref(input))?;
            let doc = &mut docs[0];
            // Dédoublonner d'abord : une image en double n'est recodée qu'une fois.
            let duplicates = dedupe(doc);
            doc.prune_objects();
            let ids: Vec<ObjectId> = doc
                .objects
                .iter()
                .filter(|(_, o)| {
                    o.as_stream()
                        .is_ok_and(|s| name_of(&s.dict, b"Subtype").as_deref() == Some(b"Image"))
                })
                .map(|(id, _)| *id)
                .collect();
            let mut images = 0;
            for (i, id) in ids.iter().enumerate() {
                ctx.cancel.check()?;
                let Some(Object::Stream(mut s)) = doc.objects.get(id).cloned() else {
                    continue;
                };
                if recompress_image(doc, &mut s, max_side, quality) {
                    doc.objects.insert(*id, Object::Stream(s));
                    images += 1;
                }
                ctx.progress.report(i as u64 + 1, ids.len() as u64 + 2);
            }
            doc.renumber_objects();
            // Miniatures de pages : inutiles, souvent lourdes.
            let pages: Vec<ObjectId> = doc.get_pages().values().copied().collect();
            for p in pages {
                if let Ok(d) = doc.get_dictionary_mut(p) {
                    d.remove(b"Thumb");
                }
            }
            doc.prune_objects();
            doc.renumber_objects();
            doc.compress();
            let stage = scratch_pdf(ctx);
            document::save(doc, &stage)?;

            // Passe qpdf : flux d'objets et recompression maximale.
            let final_path = scratch_pdf(ctx);
            let mut args = vec![
                qpdf::path_arg(&stage),
                "--object-streams=generate".to_owned(),
                "--compress-streams=y".to_owned(),
            ];
            if o.level != Level::Low {
                args.extend([
                    "--recompress-flate".to_owned(),
                    "--compression-level=9".to_owned(),
                ]);
            }
            args.push(qpdf::path_arg(&final_path));
            let structure_optimized = qpdf::run(&args).is_ok();
            let mut result = if structure_optimized {
                final_path
            } else {
                stage
            };

            let mut size_after = std::fs::metadata(&result)
                .map_err(|e| Error::io(&result, e))?
                .len();
            let mut warnings = warnings;
            if size_after >= size_before {
                // Déjà optimisé : on rend une copie de l'original plutôt
                // qu'un fichier plus gros.
                let copy = scratch_pdf(ctx);
                std::fs::copy(&input.path, &copy).map_err(|e| Error::io(&copy, e))?;
                result = copy;
                size_after = size_before;
                warnings.retain(|w| w != "output_not_encrypted");
                warnings.push("already_optimized".to_owned());
            }
            let saved_percent = if size_before > 0 {
                (1.0 - size_after as f64 / size_before as f64) * 100.0
            } else {
                0.0
            };
            let report = CompressReport {
                size_before,
                size_after,
                saved_percent: (saved_percent * 10.0).round() / 10.0,
                images_recompressed: images,
                duplicates_removed: duplicates,
                structure_optimized,
            };
            ctx.progress.report(1, 1);
            out.push(Produced {
                path: result,
                file_name: file_name(&input.path),
                warnings,
                report: serde_json::to_value(&report).ok(),
            });
        }
        Ok(out)
    }
}
