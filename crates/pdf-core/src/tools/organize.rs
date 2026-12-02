//! Organiser : réordonner, supprimer, faire pivoter, dupliquer, insérer
//! une page blanche ou les pages d'un autre PDF. La première entrée est le
//! document édité ; les suivantes sont les PDF dont on insère des pages.

use serde::{Deserialize, Serialize};

use super::common::{file_name, open_all, page_count, produce};
use crate::assemble::{assemble, AssembleOptions, PlanPage};
use crate::error::{Error, Result};
use crate::tool::{Category, InputFile, InputMode, Produced, RunContext, Tool, ToolMeta};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum OrgPage {
    /// Page `page` de l'entrée `src` (0 = document édité).
    Page {
        src: usize,
        page: u32,
        #[serde(default)]
        rotate: i64,
    },
    Blank {
        width: f64,
        height: f64,
    },
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct OrganizeOptions {
    pub pages: Vec<OrgPage>,
}

pub struct Organize;

impl Tool for Organize {
    type Options = OrganizeOptions;

    fn meta(&self) -> ToolMeta {
        ToolMeta {
            id: "organize",
            category: Category::Organize,
            input_mode: InputMode::All,
            accepts: &["pdf"],
            default_suffix: "_organise",
            path_options: &[],
        }
    }

    fn validate(&self, o: &OrganizeOptions) -> Result<()> {
        if o.pages.is_empty() {
            return Err(Error::InvalidOptions(
                "le document doit garder au moins une page".into(),
            ));
        }
        for p in &o.pages {
            match p {
                OrgPage::Page { rotate, .. } if rotate.rem_euclid(90) != 0 => {
                    return Err(Error::InvalidOptions(
                        "rotation : multiple de 90° attendu".into(),
                    ))
                }
                OrgPage::Blank { width, height }
                    if !(36.0..=14_400.0).contains(width)
                        || !(36.0..=14_400.0).contains(height) =>
                {
                    return Err(Error::InvalidOptions(
                        "taille de page blanche invalide".into(),
                    ))
                }
                _ => {}
            }
        }
        Ok(())
    }

    fn run(
        &self,
        inputs: &[InputFile],
        o: &OrganizeOptions,
        ctx: &RunContext<'_>,
    ) -> Result<Vec<Produced>> {
        let main = inputs.first().ok_or(Error::WrongInputCount {
            expected: "au moins un fichier",
            got: 0,
        })?;
        let (docs, warnings) = open_all(inputs)?;
        let plan: Vec<PlanPage> = o
            .pages
            .iter()
            .map(|p| match p {
                OrgPage::Page { src, page, rotate } => {
                    let doc = docs
                        .get(*src)
                        .ok_or_else(|| Error::InvalidOptions(format!("entrée {src} absente")))?;
                    let count = page_count(doc);
                    if *page == 0 || *page > count {
                        return Err(Error::PageOutOfRange { page: *page, count });
                    }
                    Ok(PlanPage::Page {
                        src: *src,
                        page: *page,
                        rotate: *rotate,
                    })
                }
                OrgPage::Blank { width, height } => Ok(PlanPage::Blank {
                    width: *width,
                    height: *height,
                }),
            })
            .collect::<Result<_>>()?;
        ctx.cancel.check()?;
        let mut doc = assemble(
            &docs,
            &plan,
            &AssembleOptions {
                bookmarks: vec![],
                keep_outlines: true,
            },
        )?;
        ctx.progress.report(1, 1);
        Ok(vec![produce(
            &mut doc,
            ctx,
            file_name(&main.path),
            warnings,
        )?])
    }
}
