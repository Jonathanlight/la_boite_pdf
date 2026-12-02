//! Analyse de mise en page à partir du texte positionné (PDFium) :
//! lignes, paragraphes, titres (d'après la taille des caractères), listes,
//! tableaux à filets (d'après les traits dessinés), liens et images.
//!
//! Hypothèses et limites : lecture en une colonne (haut → bas), tableaux
//! sans filets non détectés, pas de notes de bas de page ni d'en-têtes
//! répétés reconnus. Sert aux conversions depuis PDF (Markdown, Office).

use pdfium_render::prelude::*;
use serde::Serialize;

use crate::error::Result;
use crate::geometry::{page_geometry, Matrix, PageGeometry};
use crate::raster;
use crate::textlayer::{load, page_glyphs, to_display, Glyph};
use crate::tool::InputFile;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Span {
    pub text: String,
    pub bold: bool,
    pub italic: bool,
    pub link: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Block {
    Heading {
        level: u8,
        text: String,
    },
    Paragraph {
        spans: Vec<Span>,
    },
    /// `number` : numéro d'origine d'un élément de liste numérotée.
    ListItem {
        number: Option<u32>,
        spans: Vec<Span>,
    },
    Table {
        rows: Vec<Vec<String>>,
    },
    /// Image : index dans `PageLayout::images`.
    Image {
        index: usize,
    },
}

/// Position d'un bloc sur la page affichée et taille de son texte.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Frame {
    /// Gauche, haut, droite, bas, en points.
    pub rect: [f64; 4],
    pub size: f64,
}

#[derive(Debug, Clone, Serialize)]
pub struct PageLayout {
    pub number: u32,
    pub width: f64,
    pub height: f64,
    pub blocks: Vec<Block>,
    /// Position de chaque bloc (même ordre que `blocks`).
    pub frames: Vec<Frame>,
    /// Rectangles des images (points affichés) ; leurs pixels sont dans
    /// `images_png` quand l'appelant les demande.
    #[serde(skip)]
    pub images: Vec<image::DynamicImage>,
}

struct Line<'a> {
    glyphs: Vec<&'a Glyph>,
    rect: [f64; 4],
    size: f64,
}

impl Line<'_> {
    fn text(&self) -> String {
        let mut s = String::new();
        let mut prev: Option<&Glyph> = None;
        for g in &self.glyphs {
            if let Some(p) = prev {
                let gap = g.rect[0] - p.rect[2];
                if gap > g.font_size.max(1.0) * 0.25
                    && !p.text.ends_with(' ')
                    && !g.text.starts_with(' ')
                {
                    s.push(' ');
                }
            }
            s.push_str(&g.text);
            prev = Some(g);
        }
        s.split_whitespace().collect::<Vec<_>>().join(" ")
    }
}

fn lines_of<'a>(glyphs: &[&'a Glyph]) -> Vec<Line<'a>> {
    let mut lines: Vec<Line<'a>> = Vec::new();
    for g in glyphs {
        if g.text == "\r" || g.text == "\n" {
            continue;
        }
        let h = (g.rect[3] - g.rect[1]).max(1.0);
        let cy = (g.rect[1] + g.rect[3]) / 2.0;
        let same = lines.last().is_some_and(|l| {
            let lc = (l.rect[1] + l.rect[3]) / 2.0;
            (cy - lc).abs() < h.min(l.rect[3] - l.rect[1]).max(1.0) * 0.5
                && g.rect[0] >= l.rect[0] - 1.0
        });
        if same {
            if let Some(l) = lines.last_mut() {
                l.glyphs.push(g);
                if !g.text.trim().is_empty() {
                    l.rect = [
                        l.rect[0].min(g.rect[0]),
                        l.rect[1].min(g.rect[1]),
                        l.rect[2].max(g.rect[2]),
                        l.rect[3].max(g.rect[3]),
                    ];
                    l.size = l.size.max(g.font_size);
                }
            }
        } else if !g.text.trim().is_empty() {
            lines.push(Line {
                glyphs: vec![g],
                rect: g.rect,
                size: g.font_size,
            });
        }
    }
    lines.sort_by(|a, b| {
        a.rect[1]
            .total_cmp(&b.rect[1])
            .then(a.rect[0].total_cmp(&b.rect[0]))
    });
    lines
}

/// Taille du texte courant : la plus fréquente, pondérée par caractère.
fn body_size(glyphs: &[&Glyph]) -> f64 {
    let mut counts: Vec<(i64, usize)> = Vec::new();
    for g in glyphs {
        let k = (g.font_size * 2.0).round() as i64;
        match counts.iter_mut().find(|(s, _)| *s == k) {
            Some(c) => c.1 += 1,
            None => counts.push((k, 1)),
        }
    }
    counts
        .iter()
        .max_by_key(|(_, n)| *n)
        .map_or(11.0, |(s, _)| *s as f64 / 2.0)
}

fn spans_of(lines: &[&Line<'_>], links: &[([f64; 4], String)]) -> Vec<Span> {
    let mut spans: Vec<Span> = Vec::new();
    for (i, line) in lines.iter().enumerate() {
        let mut text_line: Vec<(String, bool, bool, Option<String>)> = Vec::new();
        let mut prev: Option<&Glyph> = None;
        for g in &line.glyphs {
            let cx = (g.rect[0] + g.rect[2]) / 2.0;
            let cy = (g.rect[1] + g.rect[3]) / 2.0;
            let link = links
                .iter()
                .find(|(r, _)| cx >= r[0] && cx <= r[2] && cy >= r[1] && cy <= r[3])
                .map(|(_, u)| u.clone());
            let mut t = String::new();
            if let Some(p) = prev {
                if g.rect[0] - p.rect[2] > g.font_size.max(1.0) * 0.25
                    && !p.text.ends_with(' ')
                    && !g.text.starts_with(' ')
                {
                    t.push(' ');
                }
            }
            t.push_str(&g.text);
            match text_line.last_mut() {
                Some(last) if last.1 == g.bold && last.2 == g.italic && last.3 == link => {
                    last.0.push_str(&t)
                }
                _ => text_line.push((t, g.bold, g.italic, link)),
            }
            prev = Some(g);
        }
        // Jonction des lignes : césure retirée, sinon une espace.
        let joined_hyphen = spans.last().is_some_and(|s| s.text.ends_with('-'))
            && text_line
                .first()
                .is_some_and(|f| f.0.chars().next().is_some_and(char::is_lowercase));
        if joined_hyphen {
            if let Some(s) = spans.last_mut() {
                s.text.pop();
            }
        } else if i > 0 {
            if let Some(s) = spans.last_mut() {
                s.text.push(' ');
            }
        }
        for (text, bold, italic, link) in text_line {
            match spans.last_mut() {
                Some(s) if s.bold == bold && s.italic == italic && s.link == link => {
                    s.text.push_str(&text)
                }
                _ => spans.push(Span {
                    text,
                    bold,
                    italic,
                    link,
                }),
            }
        }
    }
    // Espaces internes normalisées ; une espace de bord est gardée : elle
    // sépare deux segments de styles différents.
    for s in &mut spans {
        let lead = s.text.starts_with(char::is_whitespace);
        let trail = s.text.ends_with(char::is_whitespace);
        let core = s.text.split_whitespace().collect::<Vec<_>>().join(" ");
        s.text = format!(
            "{}{core}{}",
            if lead && !core.is_empty() { " " } else { "" },
            if trail && !core.is_empty() { " " } else { "" }
        );
    }
    spans.retain(|s| !s.text.trim().is_empty());
    if let Some(f) = spans.first_mut() {
        f.text = f.text.trim_start().to_owned();
    }
    if let Some(l) = spans.last_mut() {
        l.text = l.text.trim_end().to_owned();
    }
    spans
}

/// Marqueur de liste en début de texte : (numéro éventuel, longueur).
fn list_marker(text: &str) -> Option<(Option<u32>, usize)> {
    let t = text.trim_start();
    let first = t.chars().next()?;
    if matches!(
        first,
        '•' | '◦' | '▪' | '‣' | '–' | '-' | '*' | '·' | '\u{f0b7}'
    ) && t.chars().nth(1).is_some_and(char::is_whitespace)
    {
        return Some((None, first.len_utf8()));
    }
    let digits: String = t.chars().take_while(char::is_ascii_digit).collect();
    if !digits.is_empty() && digits.len() <= 3 {
        let rest = &t[digits.len()..];
        if (rest.starts_with(". ") || rest.starts_with(") ")) && rest.len() > 2 {
            return Some((digits.parse().ok(), digits.len() + 1));
        }
    }
    None
}

/// Filets horizontaux et verticaux (traits fins), puces dessinées et
/// images, en points affichés.
#[derive(Default)]
struct Shapes {
    h: Vec<(f64, f64, f64)>,
    v: Vec<(f64, f64, f64)>,
    bullets: Vec<[f64; 4]>,
    /// Rectangle et rang de l'objet image (ordre de parcours).
    images: Vec<([f64; 4], usize)>,
}

type Rules = Shapes;

fn pdf_matrix(m: &PdfMatrix) -> Matrix {
    Matrix([m.a(), m.b(), m.c(), m.d(), m.e(), m.f()].map(f64::from))
}

/// Parcourt les objets d'une page, en descendant dans les XObjects de
/// formulaire ; `to_page` ramène les coordonnées de l'objet à la page.
fn visit(
    o: &PdfPageObject<'_>,
    to_page: Matrix,
    depth: u32,
    f: &mut dyn FnMut(&PdfPageObject<'_>, [f64; 4]),
) {
    if let Ok(q) = o.bounds() {
        let r = q.to_rect();
        let pts = [
            (r.left().value, r.bottom().value),
            (r.right().value, r.bottom().value),
            (r.left().value, r.top().value),
            (r.right().value, r.top().value),
        ]
        .map(|(x, y)| to_page.apply(f64::from(x), f64::from(y)));
        let xs = pts.map(|p| p.0);
        let ys = pts.map(|p| p.1);
        f(
            o,
            [
                xs.iter().copied().fold(f64::MAX, f64::min),
                ys.iter().copied().fold(f64::MAX, f64::min),
                xs.iter().copied().fold(f64::MIN, f64::max),
                ys.iter().copied().fold(f64::MIN, f64::max),
            ],
        );
    }
    if let Some(form) = o.as_x_object_form_object() {
        if depth >= 8 {
            return;
        }
        let inner = form
            .matrix()
            .map_or(Matrix::IDENTITY, |m| pdf_matrix(&m))
            .then(to_page);
        for i in form.as_range() {
            if let Ok(child) = form.get(i) {
                visit(&child, inner, depth + 1, f);
            }
        }
    }
}

fn shapes(page: &PdfPage<'_>, g: &PageGeometry) -> Shapes {
    let mut r = Shapes::default();
    let Some(inv) = g.display_to_user.invert() else {
        return r;
    };
    let mut seen_images = 0;
    for o in page.objects().iter() {
        visit(&o, Matrix::IDENTITY, 0, &mut |o, user| {
            let pts = [
                (user[0], user[1]),
                (user[2], user[1]),
                (user[0], user[3]),
                (user[2], user[3]),
            ]
            .map(|(x, y)| inv.apply(x, y));
            let b = [
                pts.iter().map(|p| p.0).fold(f64::MAX, f64::min),
                pts.iter().map(|p| p.1).fold(f64::MAX, f64::min),
                pts.iter().map(|p| p.0).fold(f64::MIN, f64::max),
                pts.iter().map(|p| p.1).fold(f64::MIN, f64::max),
            ];
            let (w, h) = (b[2] - b[0], b[3] - b[1]);
            match o.object_type() {
                PdfPageObjectType::Image => {
                    if w >= 16.0 && h >= 16.0 {
                        r.images.push((b, seen_images));
                    }
                    seen_images += 1;
                }
                PdfPageObjectType::Path => {
                    if w > g.width * 0.95 && h > g.height * 0.95 {
                        return; // fond de page
                    }
                    if h <= 2.5 && w > 4.0 {
                        r.h.push(((b[1] + b[3]) / 2.0, b[0], b[2]));
                    } else if w <= 2.5 && h > 4.0 {
                        r.v.push(((b[0] + b[2]) / 2.0, b[1], b[3]));
                    } else if (2.0..=8.0).contains(&w)
                        && (2.0..=8.0).contains(&h)
                        && (w / h - 1.0).abs() < 0.35
                    {
                        r.bullets.push(b);
                    } else if o
                        .as_path_object()
                        .is_some_and(|p| p.is_stroked().unwrap_or(false))
                        && w > 4.0
                        && h > 4.0
                    {
                        // Rectangle tracé : ses quatre bords.
                        r.h.extend([(b[1], b[0], b[2]), (b[3], b[0], b[2])]);
                        r.v.extend([(b[0], b[1], b[3]), (b[2], b[1], b[3])]);
                    }
                }
                _ => {}
            }
        });
    }
    r
}

fn cluster(mut values: Vec<f64>, tol: f64) -> Vec<f64> {
    values.sort_by(f64::total_cmp);
    let mut out: Vec<f64> = Vec::new();
    for v in values {
        if out.last().is_none_or(|l| v - l > tol) {
            out.push(v);
        }
    }
    out
}

/// Tableaux à filets : grilles d'au moins 2 × 2 cellules.
fn tables(r: &Rules) -> Vec<(Vec<f64>, Vec<f64>)> {
    const T: f64 = 3.0;
    // Composantes connexes de filets qui se croisent.
    let n_h = r.h.len();
    let mut parent: Vec<usize> = (0..n_h + r.v.len()).collect();
    fn find(p: &mut [usize], mut i: usize) -> usize {
        while p[i] != i {
            p[i] = p[p[i]];
            i = p[i];
        }
        i
    }
    for (i, h) in r.h.iter().enumerate() {
        for (j, v) in r.v.iter().enumerate() {
            if v.0 >= h.1 - T && v.0 <= h.2 + T && h.0 >= v.1 - T && h.0 <= v.2 + T {
                let (a, b) = (find(&mut parent, i), find(&mut parent, n_h + j));
                parent[a] = b;
            }
        }
    }
    let mut groups: std::collections::BTreeMap<usize, (Vec<f64>, Vec<f64>)> =
        std::collections::BTreeMap::new();
    for i in 0..parent.len() {
        let root = find(&mut parent, i);
        let e = groups.entry(root).or_default();
        if i < n_h {
            e.0.push(r.h[i].0);
        } else {
            e.1.push(r.v[i - n_h].0);
        }
    }
    groups
        .into_values()
        .map(|(ys, xs)| (cluster(ys, T), cluster(xs, T)))
        .filter(|(ys, xs)| ys.len() >= 3 && xs.len() >= 3)
        .collect()
}

/// Morceaux d'une ligne séparés par un large blanc (cellules probables).
fn segments(l: &Line<'_>) -> Vec<([f64; 2], String)> {
    let mut out: Vec<([f64; 2], String)> = Vec::new();
    let mut prev: Option<&Glyph> = None;
    for g in &l.glyphs {
        if g.text.trim().is_empty() {
            continue;
        }
        let new = prev.is_none_or(|p| g.rect[0] - p.rect[2] > g.font_size.max(1.0) * 1.2);
        if new {
            out.push(([g.rect[0], g.rect[2]], String::new()));
        } else if let (Some(last), Some(p)) = (out.last_mut(), prev) {
            if g.rect[0] - p.rect[2] > g.font_size.max(1.0) * 0.25 {
                last.1.push(' ');
            }
        }
        if let Some(last) = out.last_mut() {
            last.0[1] = last.0[1].max(g.rect[2]);
            last.1.push_str(&g.text);
        }
        prev = Some(g);
    }
    out
}

/// Tableaux sans filets : au moins trois lignes consécutives découpées en
/// colonnes qui s'alignent (gauche, droite ou centre, peu importe : on
/// fusionne les intervalles occupés). Renvoie (indices des lignes, cellules).
fn aligned_tables(lines: &[Line<'_>]) -> Vec<(Vec<usize>, Vec<Vec<String>>)> {
    let segs: Vec<Vec<([f64; 2], String)>> = lines.iter().map(segments).collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < lines.len() {
        let mut j = i;
        while j < lines.len()
            && segs[j].len() >= 2
            && (j == i || lines[j].rect[1] - lines[j - 1].rect[3] < lines[j].size.max(1.0) * 2.5)
        {
            j += 1;
        }
        if j - i >= 3 {
            // Colonnes : union des intervalles occupés.
            let mut spans: Vec<[f64; 2]> = segs[i..j].iter().flatten().map(|s| s.0).collect();
            spans.sort_by(|a, b| a[0].total_cmp(&b[0]));
            let mut cols: Vec<[f64; 2]> = Vec::new();
            for sp in spans {
                match cols.last_mut() {
                    Some(c) if sp[0] <= c[1] + 2.0 => c[1] = c[1].max(sp[1]),
                    _ => cols.push(sp),
                }
            }
            let rows_n = j - i;
            let markers = segs[i..j].iter().any(|r| {
                r.first()
                    .is_some_and(|c| list_marker(&format!("{} x", c.1)).is_some())
            });
            if cols.len() >= 3 || (cols.len() == 2 && rows_n >= 4 && !markers) {
                let rows = segs[i..j]
                    .iter()
                    .map(|r| {
                        let mut row = vec![String::new(); cols.len()];
                        for (iv, text) in r {
                            if let Some(c) = cols
                                .iter()
                                .position(|c| iv[0] >= c[0] - 0.5 && iv[1] <= c[1] + 0.5)
                            {
                                if !row[c].is_empty() {
                                    row[c].push(' ');
                                }
                                row[c].push_str(text);
                            }
                        }
                        row
                    })
                    .collect();
                out.push(((i..j).collect(), rows));
                i = j;
                continue;
            }
        }
        i = j.max(i + 1);
    }
    out
}

/// Gouttière verticale d'une mise en page sur deux colonnes, si elle existe.
fn gutter(lines: &[Line<'_>], width: f64) -> Option<f64> {
    if lines.len() < 10 {
        return None;
    }
    let mut best: Option<(usize, f64)> = None;
    let mut x = width * 0.3;
    while x <= width * 0.7 {
        let crossing = lines
            .iter()
            .filter(|l| l.rect[0] < x - 2.0 && l.rect[2] > x + 2.0)
            .count();
        if best.is_none_or(|(c, _)| crossing < c) {
            best = Some((crossing, x));
        }
        x += 2.0;
    }
    let (crossing, x) = best?;
    let left = lines.iter().filter(|l| l.rect[2] <= x).count();
    let right = lines.iter().filter(|l| l.rect[0] >= x).count();
    (crossing * 10 <= lines.len() && left >= 5 && right >= 5).then_some(x)
}

/// Zone à deux colonnes : gouttière et étendue verticale de la colonne
/// de droite. Au-dessus et au-dessous, la page se lit en une colonne.
#[derive(Clone, Copy)]
struct Columns {
    x: f64,
    top: f64,
    bottom: f64,
}

impl Columns {
    fn detect(lines: &[Line<'_>], width: f64) -> Option<Columns> {
        let x = gutter(lines, width)?;
        let right: Vec<&Line<'_>> = lines.iter().filter(|l| l.rect[0] >= x - 2.0).collect();
        let top = right.iter().map(|l| l.rect[1]).fold(f64::MAX, f64::min);
        // Chaque colonne s'étend tant que ses lignes se suivent sans grand
        // écart (un titre pleine page, plus bas, en est séparé).
        let chain_end = |left: bool| {
            let mut col: Vec<&Line<'_>> = lines
                .iter()
                .filter(|l| {
                    if left {
                        l.rect[2] <= x + 2.0
                    } else {
                        l.rect[0] >= x - 2.0
                    }
                })
                .filter(|l| l.rect[3] > top)
                .collect();
            col.sort_by(|a, b| a.rect[1].total_cmp(&b.rect[1]));
            let mut end = col.first().map_or(top, |l| l.rect[3]);
            for w in col.windows(2) {
                let gap = w[1].rect[1] - w[0].rect[3] > w[0].size.max(1.0) * 2.0;
                let title = (w[1].size - w[0].size).abs() > w[0].size * 0.15;
                if gap || title {
                    break;
                }
                end = w[1].rect[3];
            }
            end
        };
        Some(Columns {
            x,
            top,
            bottom: chain_end(true).max(chain_end(false)),
        })
    }

    /// Clé de lecture : (zone, colonne, haut).
    fn key(self, r: &[f64; 4]) -> (u8, u8, f64) {
        let tol = 2.0;
        if r[3] <= self.top + tol {
            (0, 0, r[1])
        } else if r[1] >= self.bottom - tol {
            (2, 0, r[1])
        } else {
            (1, u8::from(r[0] >= self.x - tol), r[1])
        }
    }
}

fn sort_reading<T>(items: &mut [T], rect: impl Fn(&T) -> [f64; 4], cols: Option<Columns>) {
    items.sort_by(|a, b| {
        let (ra, rb) = (rect(a), rect(b));
        match cols {
            Some(c) => {
                let (ka, kb) = (c.key(&ra), c.key(&rb));
                ka.0.cmp(&kb.0)
                    .then(ka.1.cmp(&kb.1))
                    .then(ka.2.total_cmp(&kb.2))
            }
            None => ra[1].total_cmp(&rb[1]),
        }
    });
}

/// Mise en page de chaque page du document.
pub fn analyze(input: &InputFile, with_images: bool) -> Result<Vec<PageLayout>> {
    let geometry = crate::document::open(input)?;
    let lopdf_pages = geometry.doc.get_pages();
    let pdfium = raster::init(None)?;
    let doc = load(pdfium, input)?;
    let mut out = Vec::new();
    for (i, page) in doc.pages().iter().enumerate() {
        let number = u32::try_from(i + 1).unwrap_or(u32::MAX);
        let Some(&pid) = lopdf_pages.get(&number) else {
            continue;
        };
        let g = page_geometry(&geometry.doc, pid);
        let glyphs = page_glyphs(&page, &g);
        let links: Vec<([f64; 4], String)> = page
            .links()
            .iter()
            .filter_map(|l| {
                let uri = match l.action()? {
                    PdfAction::Uri(u) => u.uri().ok()?,
                    _ => return None,
                };
                Some((to_display(&g, &l.rect().ok()?)?, uri))
            })
            .collect();
        // Tableaux : glyphes affectés aux cellules, retirés du texte courant.
        let mut placed: Vec<(Frame, Block)> = Vec::new();
        let mut in_table = vec![false; glyphs.len()];
        let found = shapes(&page, &g);
        for (ys, xs) in tables(&found) {
            let mut rows = vec![vec![String::new(); xs.len() - 1]; ys.len() - 1];
            for (k, gl) in glyphs.iter().enumerate() {
                let cx = (gl.rect[0] + gl.rect[2]) / 2.0;
                let cy = (gl.rect[1] + gl.rect[3]) / 2.0;
                let row = ys.windows(2).position(|w| cy > w[0] && cy < w[1]);
                let col = xs.windows(2).position(|w| cx > w[0] && cx < w[1]);
                if let (Some(r), Some(c)) = (row, col) {
                    in_table[k] = true;
                    let cell = &mut rows[r][c];
                    if !(cell.is_empty() && gl.text.trim().is_empty()) {
                        cell.push_str(&gl.text);
                    }
                }
            }
            for r in &mut rows {
                for c in r.iter_mut() {
                    *c = c.split_whitespace().collect::<Vec<_>>().join(" ");
                }
            }
            rows.retain(|r| r.iter().any(|c| !c.is_empty()));
            if !rows.is_empty() {
                let rect = [xs[0], ys[0], xs[xs.len() - 1], ys[ys.len() - 1]];
                placed.push((Frame { rect, size: 0.0 }, Block::Table { rows }));
            }
        }
        let flow: Vec<&Glyph> = glyphs
            .iter()
            .zip(&in_table)
            .filter(|(_, t)| !**t)
            .map(|(g, _)| g)
            .collect();
        let body = body_size(&flow);
        let mut sizes: Vec<f64> = cluster(
            flow.iter()
                .map(|g| g.font_size)
                .filter(|s| *s > body * 1.15)
                .collect(),
            0.6,
        );
        sizes.reverse();
        let all_lines = lines_of(&flow);
        // Tableaux sans filets, retirés du texte courant.
        let mut consumed = vec![false; all_lines.len()];
        for (idx, rows) in aligned_tables(&all_lines) {
            let rect = idx
                .iter()
                .fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |r, &k| {
                    let l = &all_lines[k].rect;
                    [
                        r[0].min(l[0]),
                        r[1].min(l[1]),
                        r[2].max(l[2]),
                        r[3].max(l[3]),
                    ]
                });
            let size = idx.first().map_or(0.0, |&k| all_lines[k].size);
            for k in idx {
                consumed[k] = true;
            }
            placed.push((Frame { rect, size }, Block::Table { rows }));
        }
        let columns = Columns::detect(&all_lines, g.width);
        let mut lines: Vec<Line<'_>> = all_lines
            .into_iter()
            .zip(consumed)
            .filter(|(_, c)| !c)
            .map(|(l, _)| l)
            .collect();
        sort_reading(&mut lines, |l| l.rect, columns);
        // Puce dessinée juste à gauche du début de ligne.
        let bulleted = |l: &Line<'_>| {
            found.bullets.iter().any(|b| {
                let cy = (b[1] + b[3]) / 2.0;
                cy > l.rect[1]
                    && cy < l.rect[3]
                    && b[2] <= l.rect[0] + 1.0
                    && l.rect[0] - b[2] < l.size * 2.5
            })
        };
        // Regroupement des lignes en blocs.
        let mut groups: Vec<Vec<&Line<'_>>> = Vec::new();
        for l in &lines {
            let brk = match groups.last().and_then(|g| g.last()) {
                None => true,
                Some(p) => {
                    let gap = l.rect[1] - p.rect[3];
                    let zone = |r: &[f64; 4]| columns.map(|c| (c.key(r).0, c.key(r).1));
                    zone(&l.rect) != zone(&p.rect)
                        || gap < -p.size
                        || gap > p.size.max(l.size) * 0.7
                        || (l.size - p.size).abs() > p.size * 0.1
                        || list_marker(&l.text()).is_some()
                        || bulleted(l)
                        || l.glyphs.iter().all(|g| g.bold) != p.glyphs.iter().all(|g| g.bold)
                }
            };
            if brk {
                groups.push(vec![l]);
            } else if let Some(g) = groups.last_mut() {
                g.push(l);
            }
        }
        for grp in groups {
            let Some(first) = grp.first() else { continue };
            let rect = grp.iter().fold(first.rect, |r, l| {
                [
                    r[0].min(l.rect[0]),
                    r[1].min(l.rect[1]),
                    r[2].max(l.rect[2]),
                    r[3].max(l.rect[3]),
                ]
            });
            let frame = Frame {
                rect,
                size: first.size,
            };
            let text = grp.iter().map(|l| l.text()).collect::<Vec<_>>().join(" ");
            let block = if let Some(level) = sizes
                .iter()
                .position(|s| (first.size - s).abs() < 0.6)
                .filter(|_| text.chars().count() < 200)
            {
                Block::Heading {
                    level: u8::try_from(level + 1).unwrap_or(6).min(6),
                    text,
                }
            } else if bulleted(first) {
                Block::ListItem {
                    number: None,
                    spans: spans_of(&grp, &links),
                }
            } else if let Some((number, cut)) = list_marker(&text) {
                let mut spans = spans_of(&grp, &links);
                if let Some(s) = spans.first_mut() {
                    let t = s.text.trim_start();
                    s.text = t.get(cut..).unwrap_or("").trim_start().to_owned();
                }
                spans.retain(|s| !s.text.is_empty());
                Block::ListItem { number, spans }
            } else {
                Block::Paragraph {
                    spans: spans_of(&grp, &links),
                }
            };
            placed.push((frame, block));
        }
        // Images : pixels extraits si demandés (même ordre de parcours).
        let mut images = Vec::new();
        if with_images {
            for o in page.objects().iter() {
                visit(&o, Matrix::IDENTITY, 0, &mut |o, _| {
                    if let Some(img) = o.as_image_object() {
                        images.push(img.get_raw_image().ok());
                    }
                });
            }
        }
        let mut kept = Vec::new();
        for (b, k) in &found.images {
            let pixels = images
                .get(*k)
                .cloned()
                .flatten()
                .unwrap_or_else(|| image::DynamicImage::new_rgb8(1, 1));
            kept.push(pixels);
            placed.push((
                Frame {
                    rect: *b,
                    size: 0.0,
                },
                Block::Image {
                    index: kept.len() - 1,
                },
            ));
        }
        let images = kept;
        sort_reading(&mut placed, |p| p.0.rect, columns);
        let (frames, blocks) = placed.into_iter().unzip();
        out.push(PageLayout {
            number,
            width: g.width,
            height: g.height,
            blocks,
            frames,
            images,
        });
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn list_markers() {
        assert_eq!(list_marker("• Premier"), Some((None, 3)));
        assert_eq!(list_marker("12. Douze"), Some((Some(12), 3)));
        assert_eq!(list_marker("2024 était"), None);
        assert_eq!(list_marker("-5 degrés"), None);
    }

    #[test]
    fn grid_needs_two_by_two_cells() {
        let r = Rules {
            h: vec![(0.0, 0.0, 100.0), (10.0, 0.0, 100.0), (20.0, 0.0, 100.0)],
            v: vec![(0.0, 0.0, 20.0), (50.0, 0.0, 20.0), (100.0, 0.0, 20.0)],
            ..Default::default()
        };
        let t = tables(&r);
        assert_eq!(t, vec![(vec![0.0, 10.0, 20.0], vec![0.0, 50.0, 100.0])]);
        let lone = Rules {
            h: vec![(0.0, 0.0, 100.0)],
            ..Default::default()
        };
        assert!(tables(&lone).is_empty());
    }
}
