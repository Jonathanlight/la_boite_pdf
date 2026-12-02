//! Rogner : marges numériques ou cadre tracé, sur une sélection de pages.
//! Le rognage règle la `/CropBox` : le contenu masqué reste dans le
//! fichier (ce n'est pas une censure).

use lopdf::Object;
use serde::{Deserialize, Serialize};

use super::common::{file_name, open_all, produce};
use crate::document::inherited_attr;
use crate::error::{Error, Result};
use crate::geometry::page_geometry;
use crate::pages::PageSelection;
use crate::tool::{Category, InputFile, InputMode, Produced, RunContext, Tool, ToolMeta};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "mode", rename_all = "snake_case")]
pub enum CropArea {
    /// Marges à retirer, en points, dans le sens de lecture de la page.
    Margins {
        top: f64,
        right: f64,
        bottom: f64,
        left: f64,
    },
    /// Zone conservée, en fractions de la page affichée.
    Box {
        x: f64,
        y: f64,
        width: f64,
        height: f64,
    },
}

impl Default for CropArea {
    fn default() -> Self {
        CropArea::Margins {
            top: 0.0,
            right: 0.0,
            bottom: 0.0,
            left: 0.0,
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct CropOptions {
    pub area: CropArea,
    pub pages: PageSelection,
}

pub struct Crop;

fn media_box(doc: &lopdf::Document, page: lopdf::ObjectId) -> Option<[f64; 4]> {
    let arr = match inherited_attr(doc, page, b"MediaBox")? {
        Object::Array(a) => a.clone(),
        Object::Reference(id) => doc.get_object(*id).ok()?.as_array().ok()?.clone(),
        _ => return None,
    };
    let n: Vec<f64> = arr
        .iter()
        .filter_map(|o| o.as_float().ok().map(f64::from))
        .collect();
    (n.len() == 4).then(|| {
        [
            n[0].min(n[2]),
            n[1].min(n[3]),
            n[0].max(n[2]),
            n[1].max(n[3]),
        ]
    })
}

impl Tool for Crop {
    type Options = CropOptions;

    fn meta(&self) -> ToolMeta {
        ToolMeta {
            id: "crop",
            category: Category::Organize,
            input_mode: InputMode::PerFile,
            accepts: &["pdf"],
            default_suffix: "_rogne",
            path_options: &[],
        }
    }

    fn validate(&self, o: &CropOptions) -> Result<()> {
        let ok = match &o.area {
            CropArea::Margins {
                top,
                right,
                bottom,
                left,
            } => [top, right, bottom, left]
                .iter()
                .all(|v| v.is_finite() && **v >= 0.0 && **v < 5000.0),
            CropArea::Box {
                x,
                y,
                width,
                height,
            } => {
                [x, y, width, height].iter().all(|v| v.is_finite())
                    && *width > 0.01
                    && *height > 0.01
                    && *x >= 0.0
                    && *y >= 0.0
                    && x + width <= 1.0001
                    && y + height <= 1.0001
            }
        };
        if ok {
            Ok(())
        } else {
            Err(Error::InvalidOptions("zone de rognage invalide".into()))
        }
    }

    fn run(
        &self,
        inputs: &[InputFile],
        o: &CropOptions,
        ctx: &RunContext<'_>,
    ) -> Result<Vec<Produced>> {
        let mut out = Vec::new();
        for input in inputs {
            let (mut docs, warnings) = open_all(std::slice::from_ref(input))?;
            let doc = &mut docs[0];
            let selected = o.pages.resolve(doc)?;
            let pages = doc.get_pages();
            for (i, n) in selected.iter().enumerate() {
                ctx.cancel.check()?;
                let Some(&page) = pages.get(n) else { continue };
                let g = page_geometry(doc, page);
                // Rectangle conservé, en points affichés (origine en haut à gauche).
                let (l, t, r, b) = match &o.area {
                    CropArea::Margins {
                        top,
                        right,
                        bottom,
                        left,
                    } => (*left, *top, g.width - right, g.height - bottom),
                    CropArea::Box {
                        x,
                        y,
                        width,
                        height,
                    } => (
                        x * g.width,
                        y * g.height,
                        (x + width) * g.width,
                        (y + height) * g.height,
                    ),
                };
                if r - l < 10.0 || b - t < 10.0 {
                    return Err(Error::InvalidOptions(format!(
                        "la page {n} serait trop petite après rognage"
                    )));
                }
                let corners =
                    [(l, t), (r, t), (l, b), (r, b)].map(|(x, y)| g.display_to_user.apply(x, y));
                let mut rect = [
                    corners.iter().map(|c| c.0).fold(f64::MAX, f64::min),
                    corners.iter().map(|c| c.1).fold(f64::MAX, f64::min),
                    corners.iter().map(|c| c.0).fold(f64::MIN, f64::max),
                    corners.iter().map(|c| c.1).fold(f64::MIN, f64::max),
                ];
                // La CropBox doit rester dans la MediaBox.
                if let Some(m) = media_box(doc, page) {
                    rect = [
                        rect[0].max(m[0]),
                        rect[1].max(m[1]),
                        rect[2].min(m[2]),
                        rect[3].min(m[3]),
                    ];
                }
                let arr: Vec<Object> = rect.iter().map(|v| Object::Real(*v as f32)).collect();
                if let Ok(d) = doc.get_dictionary_mut(page) {
                    d.set("CropBox", arr);
                }
                ctx.progress.report(i as u64 + 1, selected.len() as u64);
            }
            out.push(produce(doc, ctx, file_name(&input.path), warnings)?);
        }
        Ok(out)
    }
}
