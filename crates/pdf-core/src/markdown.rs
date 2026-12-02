//! Rendu Markdown (CommonMark + tableaux GFM) d'une mise en page analysée.

use crate::layout::{Block, PageLayout, Span};

/// Échappe ce qui serait interprété comme de la syntaxe Markdown.
fn escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        if matches!(c, '\\' | '*' | '_' | '`' | '[' | ']' | '<' | '>' | '|') {
            out.push('\\');
        }
        out.push(c);
    }
    // Début de ligne : titres, listes, citations.
    if out.starts_with('#') || out.starts_with("- ") || out.starts_with("+ ") {
        out.insert(0, '\\');
    }
    out
}

fn inline(spans: &[Span]) -> String {
    let mut out = String::new();
    let mut space = false;
    for s in spans {
        let text = escape(s.text.trim());
        if text.is_empty() {
            space |= !s.text.is_empty();
            continue;
        }
        let mut t = match (s.bold, s.italic) {
            (true, true) => format!("***{text}***"),
            (true, false) => format!("**{text}**"),
            (false, true) => format!("*{text}*"),
            (false, false) => text,
        };
        if let Some(url) = &s.link {
            t = format!("[{t}]({})", url.replace(' ', "%20").replace(')', "%29"));
        }
        if !out.is_empty() && (space || s.text.starts_with(' ')) {
            out.push(' ');
        }
        out.push_str(&t);
        space = s.text.ends_with(' ');
    }
    out
}

/// Paragraphe coupé par un saut de page : le dernier bloc d'une page ne
/// finit pas une phrase et le premier de la suivante commence en minuscule
/// ou continue un mot.
fn continues(prev: &Block, next: &Block) -> bool {
    let (
        Block::Paragraph { spans: a } | Block::ListItem { spans: a, .. },
        Block::Paragraph { spans: b },
    ) = (prev, next)
    else {
        return false;
    };
    let end = a.last().map(|s| s.text.trim_end()).unwrap_or("");
    let start = b.first().map(|s| s.text.trim_start()).unwrap_or("");
    !end.is_empty()
        && !end.ends_with(['.', ':', '!', '?', ';', '»', '"', '”'])
        && start.chars().next().is_some_and(|c| {
            c.is_lowercase()
                || !c.is_alphanumeric()
                || c.is_uppercase() && !end.ends_with(['.', ':'])
        })
}

/// Recolle les paragraphes coupés entre deux pages.
fn joined(pages: &[PageLayout]) -> Vec<(u32, Block)> {
    let mut out: Vec<(u32, Block)> = Vec::new();
    for p in pages {
        for (i, b) in p.blocks.iter().enumerate() {
            if i == 0 {
                if let Some((_, last)) = out.last_mut() {
                    if continues(last, b) {
                        if let (
                            Block::Paragraph { spans: a } | Block::ListItem { spans: a, .. },
                            Block::Paragraph { spans: more },
                        ) = (last, b)
                        {
                            if let Some(s) = a.last_mut() {
                                if !s.text.ends_with('-') {
                                    s.text.push(' ');
                                } else {
                                    s.text.pop();
                                }
                            }
                            a.extend(more.iter().cloned());
                            continue;
                        }
                    }
                }
            }
            out.push((p.number, b.clone()));
        }
    }
    out
}

/// `image_path(page, index)` donne le chemin relatif de chaque image.
pub fn render(pages: &[PageLayout], image_path: &dyn Fn(u32, usize) -> String) -> String {
    let mut out = String::new();
    let mut prev_list = false;
    for (page, b) in &joined(pages) {
        let page = *page;
        {
            let list = matches!(b, Block::ListItem { .. });
            if !out.is_empty() && !(list && prev_list) {
                out.push('\n');
            }
            match b {
                Block::Heading { level, text } => {
                    out.push_str(&"#".repeat(usize::from(*level)));
                    out.push(' ');
                    out.push_str(&escape(text));
                }
                Block::Paragraph { spans } => out.push_str(&inline(spans)),
                Block::ListItem { number, spans } => {
                    match number {
                        Some(n) => out.push_str(&format!("{n}. ")),
                        None => out.push_str("- "),
                    }
                    out.push_str(&inline(spans));
                }
                Block::Table { rows } => {
                    let cols = rows.iter().map(Vec::len).max().unwrap_or(0);
                    for (i, r) in rows.iter().enumerate() {
                        out.push('|');
                        for c in 0..cols {
                            out.push(' ');
                            out.push_str(&escape(r.get(c).map_or("", String::as_str)));
                            out.push_str(" |");
                        }
                        out.push('\n');
                        if i == 0 {
                            out.push('|');
                            out.push_str(&" --- |".repeat(cols));
                            out.push('\n');
                        }
                    }
                    out.pop();
                }
                Block::Image { index } => {
                    out.push_str(&format!("![]({})", image_path(page, *index)))
                }
            }
            out.push('\n');
            prev_list = list;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn span(t: &str, bold: bool, link: Option<&str>) -> Span {
        Span {
            text: t.into(),
            bold,
            italic: false,
            link: link.map(str::to_owned),
        }
    }

    #[test]
    fn renders_blocks() {
        let page = PageLayout {
            number: 1,
            width: 595.0,
            height: 842.0,
            images: vec![],
            frames: vec![],
            blocks: vec![
                Block::Heading {
                    level: 1,
                    text: "Rapport".into(),
                },
                Block::Paragraph {
                    spans: vec![
                        span("Voir", false, None),
                        span(" le site", false, Some("https://example.org")),
                        span(" 3*2", true, None),
                    ],
                },
                Block::ListItem {
                    number: None,
                    spans: vec![span("un", false, None)],
                },
                Block::ListItem {
                    number: None,
                    spans: vec![span("deux", false, None)],
                },
                Block::Table {
                    rows: vec![vec!["A".into(), "B".into()], vec!["1".into(), "x|y".into()]],
                },
                Block::Image { index: 0 },
            ],
        };
        let md = render(&[page], &|p, i| format!("images/p{p}-{i}.png"));
        assert_eq!(md.clone(), "# Rapport\n\nVoir [le site](https://example.org) **3\\*2**\n\n- un\n- deux\n\n| A | B |\n| --- | --- |\n| 1 | x\\|y |\n\n![](images/p1-0.png)\n");
    }
}

#[cfg(test)]
mod join_tests {
    use super::*;

    fn para(t: &str) -> Block {
        Block::Paragraph {
            spans: vec![Span {
                text: t.into(),
                bold: false,
                italic: false,
                link: None,
            }],
        }
    }

    #[test]
    fn page_breaks_inside_a_sentence_are_joined() {
        let page = |n, blocks| PageLayout {
            number: n,
            width: 1.0,
            height: 1.0,
            blocks,
            frames: vec![],
            images: vec![],
        };
        let md = render(
            &[
                page(1, vec![para("Une phrase coupée par la")]),
                page(2, vec![para("page suivante."), para("Autre.")]),
            ],
            &|_, _| String::new(),
        );
        assert_eq!(md, "Une phrase coupée par la page suivante.\n\nAutre.\n");
        let md = render(
            &[page(1, vec![para("Fin.")]), page(2, vec![para("Début.")])],
            &|_, _| String::new(),
        );
        assert_eq!(md, "Fin.\n\nDébut.\n");
    }
}
