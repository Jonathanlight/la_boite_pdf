//! Diviser : par plages, toutes les N pages, extraction, une page par
//! fichier ou par taille maximale.

use std::collections::HashSet;

use lopdf::{Document, Object, ObjectId};
use serde::{Deserialize, Serialize};

use super::common::{open_all, page_count, produce, stem};
use crate::assemble::{assemble, AssembleOptions, PlanPage};
use crate::error::{Error, Result};
use crate::pages::parse_ranges;
use crate::tool::{Category, InputFile, InputMode, Produced, RunContext, Tool, ToolMeta};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "mode", rename_all = "snake_case")]
pub enum SplitMode {
    /// Plages séparées par des virgules (`1-3, 4-6, 7-`) : un fichier par
    /// plage, ou un seul fichier si `merge`.
    Ranges {
        ranges: String,
        #[serde(default)]
        merge: bool,
    },
    /// Toutes les `n` pages.
    Every { n: u32 },
    /// Pages choisies (`1, 3, 5-7`), réunies dans un seul fichier.
    Extract { pages: String },
    /// Une page par fichier.
    Single,
    /// Fichiers d'au plus `max_bytes` octets (estimation).
    MaxSize { max_bytes: u64 },
}

impl Default for SplitMode {
    fn default() -> Self {
        SplitMode::Every { n: 1 }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct SplitOptions {
    #[serde(flatten)]
    pub mode: SplitMode,
}

pub struct Split;

/// Groupes de pages : un groupe = un fichier produit.
fn groups(doc: &Document, mode: &SplitMode) -> Result<Vec<Vec<u32>>> {
    let count = page_count(doc);
    Ok(match mode {
        SplitMode::Ranges { ranges, merge } => {
            let parts: Vec<Vec<u32>> = ranges
                .split([',', ';'])
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(|g| parse_ranges(g, count))
                .collect::<Result<_>>()?;
            if parts.is_empty() {
                return Err(Error::InvalidPageRange {
                    input: ranges.clone(),
                    reason: "aucune plage".into(),
                });
            }
            if *merge {
                vec![parts.concat()]
            } else {
                parts
            }
        }
        SplitMode::Every { n } => {
            let all: Vec<u32> = (1..=count).collect();
            all.chunks(usize::try_from(*n).unwrap_or(1).max(1))
                .map(<[u32]>::to_vec)
                .collect()
        }
        SplitMode::Extract { pages } => vec![parse_ranges(pages, count)?],
        SplitMode::Single => (1..=count).map(|p| vec![p]).collect(),
        SplitMode::MaxSize { max_bytes } => by_size(doc, *max_bytes),
    })
}

/// Objets atteignables depuis une page, sans remonter l'arbre des pages.
fn reachable(doc: &Document, start: ObjectId, seen: &mut HashSet<ObjectId>) -> u64 {
    let mut size = 0u64;
    let mut stack = vec![start];
    while let Some(id) = stack.pop() {
        if !seen.insert(id) {
            continue;
        }
        let Ok(obj) = doc.get_object(id) else {
            continue;
        };
        size += 40;
        let visit = |o: &Object, stack: &mut Vec<ObjectId>| {
            if let Object::Reference(r) = o {
                stack.push(*r);
            }
        };
        match obj {
            Object::Stream(s) => {
                size += s.content.len() as u64;
                for (k, v) in s.dict.iter() {
                    if k != b"Parent" {
                        walk(v, &mut |o| visit(o, &mut stack));
                    }
                }
            }
            Object::Dictionary(d) => {
                for (k, v) in d.iter() {
                    if k != b"Parent" && k != b"P" {
                        walk(v, &mut |o| visit(o, &mut stack));
                    }
                }
            }
            other => walk(other, &mut |o| visit(o, &mut stack)),
        }
    }
    size
}

fn walk(o: &Object, f: &mut dyn FnMut(&Object)) {
    match o {
        Object::Array(a) => a.iter().for_each(|x| walk(x, f)),
        Object::Dictionary(d) => d.iter().for_each(|(_, v)| walk(v, f)),
        other => f(other),
    }
}

/// Regroupe les pages en estimant la taille de chaque fichier : les
/// ressources partagées (polices, images) ne comptent qu'une fois par
/// fichier.
fn by_size(doc: &Document, max: u64) -> Vec<Vec<u32>> {
    let mut out = Vec::new();
    let mut group = Vec::new();
    let mut seen = HashSet::new();
    let mut size = 2_000u64;
    for (n, id) in doc.get_pages() {
        let mut trial = seen.clone();
        let added = reachable(doc, id, &mut trial);
        if !group.is_empty() && size + added > max {
            out.push(std::mem::take(&mut group));
            seen.clear();
            size = 2_000;
            size += reachable(doc, id, &mut seen);
        } else {
            seen = trial;
            size += added;
        }
        group.push(n);
    }
    if !group.is_empty() {
        out.push(group);
    }
    out
}

fn label(pages: &[u32]) -> String {
    // 1-3 si contigu, sinon première-dernière avec le nombre de pages.
    match (pages.first(), pages.last()) {
        (Some(a), Some(b)) if a == b => format!("p{a}"),
        (Some(a), Some(b)) if pages.windows(2).all(|w| w[1] == w[0] + 1) => format!("p{a}-{b}"),
        (Some(a), Some(_)) => format!("p{a}+{}", pages.len() - 1),
        _ => "vide".into(),
    }
}

impl Tool for Split {
    type Options = SplitOptions;

    fn meta(&self) -> ToolMeta {
        ToolMeta {
            id: "split",
            category: Category::Organize,
            input_mode: InputMode::PerFile,
            accepts: &["pdf"],
            default_suffix: "",
            path_options: &[],
        }
    }

    fn validate(&self, o: &SplitOptions) -> Result<()> {
        match &o.mode {
            SplitMode::Every { n: 0 } => {
                Err(Error::InvalidOptions("N doit valoir au moins 1".into()))
            }
            SplitMode::MaxSize { max_bytes } if *max_bytes < 10_000 => Err(Error::InvalidOptions(
                "taille maximale trop petite (10 Ko min.)".into(),
            )),
            _ => Ok(()),
        }
    }

    fn run(
        &self,
        inputs: &[InputFile],
        o: &SplitOptions,
        ctx: &RunContext<'_>,
    ) -> Result<Vec<Produced>> {
        let mut out = Vec::new();
        for input in inputs {
            let (docs, warnings) = open_all(std::slice::from_ref(input))?;
            let groups = groups(&docs[0], &o.mode)?;
            let base = stem(&input.path);
            let total = groups.len() as u64;
            for (i, g) in groups.iter().enumerate() {
                ctx.cancel.check()?;
                let plan: Vec<PlanPage> = g
                    .iter()
                    .map(|&page| PlanPage::Page {
                        src: 0,
                        page,
                        rotate: 0,
                    })
                    .collect();
                let mut doc = assemble(
                    &docs,
                    &plan,
                    &AssembleOptions {
                        bookmarks: vec![],
                        keep_outlines: true,
                    },
                )?;
                out.push(produce(
                    &mut doc,
                    ctx,
                    format!("{base}_{}.pdf", label(g)),
                    warnings.clone(),
                )?);
                ctx.progress.report(i as u64 + 1, total);
            }
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn labels() {
        assert_eq!(label(&[3]), "p3");
        assert_eq!(label(&[1, 2, 3]), "p1-3");
        assert_eq!(label(&[1, 5, 7]), "p1+2");
    }
}
