//! Formulaires : remplir les champs existants, en créer, poser des
//! signatures dans les champs de signature, puis aplatir si demandé.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::common::{file_name, open_all, produce};
use super::sign::{stamp, validate_placement, Placement};
use crate::error::{Error, Result};
use crate::forms::{self, FieldValue, NewField};
use crate::tool::{Category, InputFile, InputMode, Produced, RunContext, Tool, ToolMeta};

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct FormsOptions {
    /// Valeurs par nom complet de champ.
    pub values: BTreeMap<String, FieldValue>,
    /// Champs à créer.
    pub create: Vec<NewField>,
    /// Éléments visuels (signatures posées dans les champs de signature).
    pub stamps: Vec<Placement>,
    /// Aplatir : les champs deviennent du contenu fixe.
    pub flatten: bool,
}

pub struct Forms;

impl Tool for Forms {
    type Options = FormsOptions;

    fn meta(&self) -> ToolMeta {
        ToolMeta {
            id: "forms",
            category: Category::Edit,
            input_mode: InputMode::PerFile,
            accepts: &["pdf"],
            default_suffix: "_rempli",
            path_options: &["stamps.*.content.path"],
        }
    }

    fn validate(&self, o: &FormsOptions) -> Result<()> {
        if o.values.is_empty() && o.create.is_empty() && o.stamps.is_empty() && !o.flatten {
            return Err(Error::InvalidOptions(
                "rien à faire : aucune valeur, aucun champ, aucun aplatissement".into(),
            ));
        }
        o.stamps.iter().try_for_each(validate_placement)
    }

    fn run(
        &self,
        inputs: &[InputFile],
        o: &FormsOptions,
        ctx: &RunContext<'_>,
    ) -> Result<Vec<Produced>> {
        let mut out = Vec::new();
        for input in inputs {
            ctx.cancel.check()?;
            let (mut docs, mut warnings) = open_all(std::slice::from_ref(input))?;
            let doc = &mut docs[0];
            if !o.create.is_empty() {
                forms::create(doc, &o.create)?;
            }
            if !o.values.is_empty() {
                let unknown = forms::fill(doc, &o.values)?;
                if !unknown.is_empty() {
                    warnings.push("unknown_fields".to_owned());
                }
            }
            if !o.stamps.is_empty() {
                stamp(doc, &o.stamps)?;
            }
            if o.flatten {
                forms::flatten(doc)?;
            }
            doc.prune_objects();
            doc.renumber_objects();
            out.push(produce(doc, ctx, file_name(&input.path), warnings)?);
        }
        Ok(out)
    }
}
