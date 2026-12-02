use serde::{Deserialize, Serialize};

use lopdf::Document;

use crate::document::page_display_size;
use crate::error::{Error, Result};

/// Sélection de pages, commune à tous les outils qui agissent sur une
/// partie du document.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "value", rename_all = "snake_case")]
pub enum PageSelection {
    #[default]
    All,
    Even,
    Odd,
    Portrait,
    Landscape,
    /// Syntaxe : `1-3, 5, 8-` (numérotation à partir de 1, bornes
    /// incluses, `8-` = jusqu'à la fin, `-3` = du début à 3).
    Ranges(String),
}

/// Résout une expression de plages en numéros de page triés et sans
/// doublon (numérotation à partir de 1).
pub fn parse_ranges(input: &str, page_count: u32) -> Result<Vec<u32>> {
    let err = |reason: &str| Error::InvalidPageRange {
        input: input.to_owned(),
        reason: reason.to_owned(),
    };
    let mut pages = Vec::new();
    for part in input
        .split([',', ';'])
        .map(str::trim)
        .filter(|p| !p.is_empty())
    {
        let (start, end) = match part.split_once('-') {
            None => {
                let n = parse_page(part).ok_or_else(|| err("nombre attendu"))?;
                (n, n)
            }
            Some((a, b)) => {
                let a = a.trim();
                let b = b.trim();
                let start = if a.is_empty() {
                    1
                } else {
                    parse_page(a).ok_or_else(|| err("début de plage invalide"))?
                };
                let end = if b.is_empty() {
                    page_count
                } else {
                    parse_page(b).ok_or_else(|| err("fin de plage invalide"))?
                };
                (start, end)
            }
        };
        if start > end {
            return Err(err("le début dépasse la fin"));
        }
        if end > page_count {
            return Err(Error::PageOutOfRange {
                page: end,
                count: page_count,
            });
        }
        pages.extend(start..=end);
    }
    if pages.is_empty() {
        return Err(err("aucune page sélectionnée"));
    }
    pages.sort_unstable();
    pages.dedup();
    Ok(pages)
}

impl PageSelection {
    /// Numéros des pages retenues dans `doc` (à partir de 1, triés).
    pub fn resolve(&self, doc: &Document) -> Result<Vec<u32>> {
        let pages = doc.get_pages();
        let count = u32::try_from(pages.len()).unwrap_or(u32::MAX);
        let by_orientation = |portrait: bool| {
            pages
                .iter()
                .filter(|(_, id)| {
                    page_display_size(doc, **id).is_some_and(|(w, h)| (h >= w) == portrait)
                })
                .map(|(n, _)| *n)
                .collect()
        };
        Ok(match self {
            PageSelection::All => (1..=count).collect(),
            PageSelection::Even => (1..=count).filter(|n| n % 2 == 0).collect(),
            PageSelection::Odd => (1..=count).filter(|n| n % 2 == 1).collect(),
            PageSelection::Portrait => by_orientation(true),
            PageSelection::Landscape => by_orientation(false),
            PageSelection::Ranges(expr) => parse_ranges(expr, count)?,
        })
    }
}

fn parse_page(s: &str) -> Option<u32> {
    s.parse::<u32>().ok().filter(|n| *n >= 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_mixed_ranges() {
        assert_eq!(
            parse_ranges("1-3, 5, 8-", 10).unwrap(),
            vec![1, 2, 3, 5, 8, 9, 10]
        );
        assert_eq!(parse_ranges("-2;2", 10).unwrap(), vec![1, 2]);
    }

    #[test]
    fn rejects_bad_input_without_panicking() {
        for bad in ["", "0", "a-b", "5-2", "1--3", "99999999999"] {
            assert!(parse_ranges(bad, 10).is_err(), "{bad} devrait être refusé");
        }
        assert!(matches!(
            parse_ranges("11", 10),
            Err(Error::PageOutOfRange { .. })
        ));
    }

    #[test]
    fn serializes_as_tagged_json() {
        let s = serde_json::to_string(&PageSelection::Ranges("1-2".into())).unwrap();
        assert_eq!(s, r#"{"kind":"ranges","value":"1-2"}"#);
        let all: PageSelection = serde_json::from_str(r#"{"kind":"all"}"#).unwrap();
        assert_eq!(all, PageSelection::All);
    }
}
