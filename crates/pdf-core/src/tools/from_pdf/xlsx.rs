//! Écriture Excel : une feuille par tableau détecté (avec ou sans
//! filets), nombres et pourcentages reconnus. Sans aucun tableau, une
//! feuille par page avec le texte, ligne à ligne.

use rust_xlsxwriter::{Format, Workbook};

use crate::error::{Error, Result};
use crate::layout::{Block, PageLayout};

/// Valeur d'une cellule : nombre (et pourcentage) ou texte.
#[derive(Debug, PartialEq)]
pub(crate) enum Cell {
    Number(f64),
    Percent(f64),
    Text(String),
}

/// Reconnaît « 1 200 », « 1,234.50 », « 12,5 % », « -3 € », « (45,00) ».
pub(crate) fn parse_cell(s: &str) -> Cell {
    let t = s.trim();
    let mut core: String = t
        .chars()
        .filter(|c| {
            !matches!(
                c,
                ' ' | '\u{a0}' | '\u{202f}' | '\u{2009}' | '€' | '$' | '£'
            )
        })
        .collect();
    let percent = core.ends_with('%');
    if percent {
        core.pop();
    }
    let negative_paren = core.starts_with('(') && core.ends_with(')');
    if negative_paren {
        core = core[1..core.len() - 1].to_owned();
    }
    let valid = !core.is_empty()
        && core
            .chars()
            .all(|c| c.is_ascii_digit() || matches!(c, ',' | '.' | '+' | '-'))
        && core.chars().any(|c| c.is_ascii_digit());
    // Zéro initial sans décimale (téléphone, code) : du texte.
    let leading_zero = core.len() > 1
        && core.starts_with('0')
        && core.as_bytes().get(1).is_some_and(u8::is_ascii_digit);
    if !valid || leading_zero {
        return Cell::Text(t.to_owned());
    }
    // Séparateur décimal : le dernier de « , » et « . » s'il est suivi de
    // 1, 2 ou 3+ chiffres non groupés par trois avec un autre séparateur.
    let (comma, dot) = (core.rfind(','), core.rfind('.'));
    let normalized = match (comma, dot) {
        (Some(c), Some(d)) if c > d => core.replace('.', "").replace(',', "."),
        (Some(_), Some(_)) => core.replace(',', ""),
        (Some(c), None) => {
            // « 1,234 » (milliers anglais) contre « 12,5 » (décimale).
            if core.matches(',').count() > 1
                || (core.len() - c - 1 == 3
                    && !core[..c].contains('-')
                    && core[..c].len() <= 3
                    && !percent)
            {
                core.replace(',', "")
            } else {
                core.replace(',', ".")
            }
        }
        (None, Some(d))
            if core.matches('.').count() > 1
                || (core.len() - d - 1 == 3
                    && core[..d].trim_start_matches(['+', '-']).len() <= 3
                    && t.contains(' ')) =>
        {
            core.replace('.', "")
        }
        _ => core.clone(),
    };
    match normalized.parse::<f64>() {
        Ok(mut v) if v.is_finite() => {
            if negative_paren {
                v = -v;
            }
            if percent {
                Cell::Percent(v / 100.0)
            } else {
                Cell::Number(v)
            }
        }
        _ => Cell::Text(t.to_owned()),
    }
}

fn err(e: rust_xlsxwriter::XlsxError) -> Error {
    Error::Internal(format!("Excel : {e}"))
}

/// Classeur et nombre de tableaux trouvés.
pub fn build(pages: &[PageLayout]) -> Result<(Vec<u8>, usize)> {
    let mut wb = Workbook::new();
    let header = Format::new().set_bold();
    let percent = Format::new().set_num_format("0.0%");
    let mut tables = 0;
    for p in pages {
        let mut k = 0;
        for b in &p.blocks {
            let Block::Table { rows } = b else { continue };
            k += 1;
            tables += 1;
            let ws = wb.add_worksheet();
            ws.set_name(
                format!("Page {} - tableau {k}", p.number)
                    .chars()
                    .take(31)
                    .collect::<String>(),
            )
            .map_err(err)?;
            for (r, row) in rows.iter().enumerate() {
                let r = u32::try_from(r).unwrap_or(u32::MAX);
                for (c, text) in row.iter().enumerate() {
                    let c = u16::try_from(c).unwrap_or(u16::MAX);
                    if r == 0 {
                        ws.write_string_with_format(r, c, text, &header)
                            .map_err(err)?;
                        continue;
                    }
                    match parse_cell(text) {
                        Cell::Number(v) => ws.write_number(r, c, v).map(|_| ()),
                        Cell::Percent(v) => {
                            ws.write_number_with_format(r, c, v, &percent).map(|_| ())
                        }
                        Cell::Text(t) if t.is_empty() => Ok(()),
                        Cell::Text(t) => ws.write_string(r, c, t).map(|_| ()),
                    }
                    .map_err(err)?;
                }
            }
            ws.autofit();
        }
    }
    if tables == 0 {
        for p in pages {
            let ws = wb.add_worksheet();
            ws.set_name(format!("Page {}", p.number)).map_err(err)?;
            let mut r = 0u32;
            for b in &p.blocks {
                let text = match b {
                    Block::Heading { text, .. } => text.clone(),
                    Block::Paragraph { spans } | Block::ListItem { spans, .. } => {
                        spans.iter().map(|s| s.text.as_str()).collect::<String>()
                    }
                    _ => continue,
                };
                ws.write_string(r, 0, text).map_err(err)?;
                r += 1;
            }
        }
    }
    if pages.is_empty() {
        wb.add_worksheet();
    }
    Ok((wb.save_to_buffer().map_err(err)?, tables))
}

#[cfg(test)]
mod tests {
    use super::{parse_cell, Cell};

    #[test]
    fn numbers_in_french_and_english() {
        assert_eq!(parse_cell("1 200"), Cell::Number(1200.0));
        assert_eq!(parse_cell("4,50"), Cell::Number(4.5));
        assert_eq!(parse_cell("1.234,56 €"), Cell::Number(1234.56));
        assert_eq!(parse_cell("1,234.56"), Cell::Number(1234.56));
        assert_eq!(parse_cell("+12,5 %"), Cell::Percent(0.125));
        assert_eq!(parse_cell("(45,00)"), Cell::Number(-45.0));
        assert_eq!(parse_cell("2.75"), Cell::Number(2.75));
        assert_eq!(parse_cell("Nord"), Cell::Text("Nord".into()));
        assert_eq!(parse_cell("2024-01-31"), Cell::Text("2024-01-31".into()));
        assert_eq!(
            parse_cell("06 12 34 56 78"),
            Cell::Text("06 12 34 56 78".into())
        );
        assert_eq!(parse_cell("0,5"), Cell::Number(0.5));
    }
}
