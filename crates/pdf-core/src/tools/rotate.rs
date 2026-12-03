//! Outil pilote du jalon J0 : il valide la chaîne complète (trait `Tool`,
//! file de tâches, CLI, sorties). L'interface dédiée arrive au jalon J3.

use lopdf::Object;
use serde::{Deserialize, Serialize};

use crate::document::{self, page_rotation};
use crate::error::Result;
use crate::pages::PageSelection;
use crate::tool::{Category, InputFile, InputMode, Produced, RunContext, Tool, ToolMeta};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Angle {
    #[default]
    #[serde(rename = "90")]
    Quarter,
    #[serde(rename = "180")]
    Half,
    #[serde(rename = "270")]
    ThreeQuarters,
}

impl Angle {
    fn degrees(self) -> i64 {
        match self {
            Angle::Quarter => 90,
            Angle::Half => 180,
            Angle::ThreeQuarters => 270,
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct RotateOptions {
    /// Rotation horaire ajoutée à la rotation actuelle de chaque page.
    pub angle: Angle,
    pub pages: PageSelection,
}

pub struct Rotate;

impl Tool for Rotate {
    type Options = RotateOptions;

    fn meta(&self) -> ToolMeta {
        ToolMeta {
            id: "rotate",
            category: Category::Organize,
            input_mode: InputMode::PerFile,
            accepts: super::images_to_pdf::PDF_OR_IMAGES,
            default_suffix: "_pivote",
            path_options: &[],
        }
    }

    fn run(
        &self,
        inputs: &[InputFile],
        options: &RotateOptions,
        ctx: &RunContext<'_>,
    ) -> Result<Vec<Produced>> {
        let mut out = Vec::with_capacity(inputs.len());
        for input in inputs {
            ctx.cancel.check()?;
            let mut pdf = document::open(input)?;
            let selected = options.pages.resolve(&pdf.doc)?;
            let pages = pdf.doc.get_pages();
            let total = selected.len() as u64;

            for (i, n) in selected.iter().enumerate() {
                ctx.cancel.check()?;
                let Some(&id) = pages.get(n) else { continue };
                // La rotation peut être héritée d'un nœud parent : on lit la
                // valeur effective et on l'écrit sur la page elle-même.
                let new = (page_rotation(&pdf.doc, id) + options.angle.degrees()).rem_euclid(360);
                if let Ok(dict) = pdf.doc.get_dictionary_mut(id) {
                    dict.set("Rotate", Object::Integer(new));
                }
                ctx.progress.report(i as u64 + 1, total);
            }

            let name = file_name_of(&input.path);
            let dest = ctx.scratch.join(format!("{}.pdf", uuid::Uuid::new_v4()));
            document::save(&mut pdf.doc, &dest)?;
            let mut warnings = Vec::new();
            if pdf.was_encrypted {
                warnings.push("output_not_encrypted".to_owned());
            }
            out.push(Produced {
                path: dest,
                file_name: name,
                warnings,
                report: None,
            });
        }
        Ok(out)
    }
}

fn file_name_of(path: &std::path::Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "document.pdf".to_owned())
}
