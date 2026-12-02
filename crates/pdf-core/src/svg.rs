//! Conversion d'un SVG de signature en opérateurs de dessin PDF vectoriels.
//!
//! Sous-ensemble pris en charge : `<svg viewBox>`, `<g>` et `<path d>` avec
//! `fill`, `fill-rule`, `stroke`, `stroke-width`, `transform`. C'est ce que
//! produisent le tracé manuscrit (perfect-freehand), le texte converti en
//! contours (opentype.js) et la vectorisation d'image (vtracer). Tout le
//! reste est ignoré, sans erreur.

use std::fmt::Write as _;

use svgtypes::{SimplePathSegment, SimplifyingPathParser, Transform};

use crate::error::{Error, Result};
use crate::geometry::Matrix;

/// SVG prêt à être dessiné : boîte de vue et opérateurs (en coordonnées
/// SVG, axe y vers le bas).
#[derive(Debug, Clone)]
pub struct VectorArt {
    pub view_box: [f64; 4],
    pub ops: String,
}

/// Limites défensives : un SVG fourni par l'utilisateur ne doit pas pouvoir
/// produire un flux PDF démesuré.
const MAX_SVG_BYTES: usize = 8 * 1024 * 1024;
const MAX_SEGMENTS: usize = 2_000_000;

pub fn fmt_num(out: &mut String, v: f64) {
    if !v.is_finite() {
        out.push('0');
        return;
    }
    let r = (v * 1000.0).round() / 1000.0;
    if r == r.trunc() && r.abs() < 1e15 {
        let _ = write!(out, "{}", r as i64);
    } else {
        let s = format!("{r:.3}");
        out.push_str(s.trim_end_matches('0').trim_end_matches('.'));
    }
}

fn nums(out: &mut String, values: &[f64], op: &str) {
    for v in values {
        fmt_num(out, *v);
        out.push(' ');
    }
    out.push_str(op);
    out.push('\n');
}

fn invalid(reason: impl Into<String>) -> Error {
    Error::InvalidOptions(format!("SVG de signature invalide : {}", reason.into()))
}

#[derive(Clone, Copy)]
struct Style {
    fill: bool,
    stroke: bool,
    stroke_width: f64,
    even_odd: bool,
}

fn parse_transform(s: Option<&str>) -> Result<Matrix> {
    match s {
        None => Ok(Matrix::IDENTITY),
        Some(t) => {
            let t: Transform = t
                .parse()
                .map_err(|e: svgtypes::Error| invalid(e.to_string()))?;
            Ok(Matrix([t.a, t.b, t.c, t.d, t.e, t.f]))
        }
    }
}

fn style_of(node: roxmltree::Node<'_, '_>, parent: Style) -> Style {
    let mut st = parent;
    if let Some(f) = node.attribute("fill") {
        st.fill = f.trim() != "none";
    }
    if let Some(s) = node.attribute("stroke") {
        st.stroke = s.trim() != "none";
    }
    if let Some(w) = node
        .attribute("stroke-width")
        .and_then(|w| w.trim().parse::<f64>().ok())
    {
        st.stroke_width = w.max(0.0);
    }
    if let Some(r) = node.attribute("fill-rule") {
        st.even_odd = r.trim() == "evenodd";
    }
    st
}

fn emit_path(d: &str, m: &Matrix, st: Style, out: &mut String, budget: &mut usize) -> Result<()> {
    let mut any = false;
    let mut last = (0.0, 0.0);
    for seg in SimplifyingPathParser::from(d) {
        if *budget == 0 {
            return Err(invalid("trop de segments"));
        }
        *budget -= 1;
        let seg = seg.map_err(|e| invalid(e.to_string()))?;
        match seg {
            SimplePathSegment::MoveTo { x, y } => {
                let p = m.apply(x, y);
                nums(out, &[p.0, p.1], "m");
                last = (x, y);
            }
            SimplePathSegment::LineTo { x, y } => {
                let p = m.apply(x, y);
                nums(out, &[p.0, p.1], "l");
                last = (x, y);
            }
            SimplePathSegment::CurveTo {
                x1,
                y1,
                x2,
                y2,
                x,
                y,
            } => {
                let (a, b, c) = (m.apply(x1, y1), m.apply(x2, y2), m.apply(x, y));
                nums(out, &[a.0, a.1, b.0, b.1, c.0, c.1], "c");
                last = (x, y);
            }
            SimplePathSegment::Quadratic { x1, y1, x, y } => {
                // Une quadratique s'écrit exactement comme une cubique.
                let (x0, y0) = last;
                let c1 = (x0 + 2.0 / 3.0 * (x1 - x0), y0 + 2.0 / 3.0 * (y1 - y0));
                let c2 = (x + 2.0 / 3.0 * (x1 - x), y + 2.0 / 3.0 * (y1 - y));
                let (a, b, c) = (m.apply(c1.0, c1.1), m.apply(c2.0, c2.1), m.apply(x, y));
                nums(out, &[a.0, a.1, b.0, b.1, c.0, c.1], "c");
                last = (x, y);
            }
            SimplePathSegment::ClosePath => out.push_str("h\n"),
        }
        any = true;
    }
    if !any {
        return Ok(());
    }
    let op = match (st.fill, st.stroke, st.even_odd) {
        (true, true, false) => "B",
        (true, true, true) => "B*",
        (true, false, false) => "f",
        (true, false, true) => "f*",
        (false, true, _) => "S",
        (false, false, _) => "n",
    };
    out.push_str(op);
    out.push('\n');
    Ok(())
}

fn walk(
    node: roxmltree::Node<'_, '_>,
    m: Matrix,
    st: Style,
    out: &mut String,
    budget: &mut usize,
    depth: usize,
) -> Result<()> {
    if depth > 32 {
        return Err(invalid("imbrication trop profonde"));
    }
    for child in node.children().filter(|n| n.is_element()) {
        let local = parse_transform(child.attribute("transform"))?.then(m);
        let cst = style_of(child, st);
        match child.tag_name().name() {
            "g" => walk(child, local, cst, out, budget, depth + 1)?,
            "path" => {
                if let Some(d) = child.attribute("d") {
                    if cst.stroke {
                        // L'épaisseur suit l'échelle moyenne du transform local.
                        let [a, b, c, d2, ..] = local.0;
                        let scale = ((a * d2 - b * c).abs()).sqrt();
                        let mut w = String::new();
                        nums(&mut w, &[cst.stroke_width * scale], "w");
                        out.push_str(&w);
                    }
                    emit_path(d, &local, cst, out, budget)?;
                }
            }
            _ => {}
        }
    }
    Ok(())
}

pub fn parse(svg: &str) -> Result<VectorArt> {
    if svg.len() > MAX_SVG_BYTES {
        return Err(invalid("fichier trop volumineux"));
    }
    let doc = roxmltree::Document::parse(svg).map_err(|e| invalid(e.to_string()))?;
    let root = doc.root_element();
    if root.tag_name().name() != "svg" {
        return Err(invalid("élément racine <svg> attendu"));
    }
    let view_box = match root.attribute("viewBox") {
        Some(vb) => {
            let v: Vec<f64> = vb
                .split(|c: char| c == ',' || c.is_whitespace())
                .filter(|s| !s.is_empty())
                .filter_map(|s| s.parse().ok())
                .collect();
            match v.as_slice() {
                [x, y, w, h] if *w > 0.0 && *h > 0.0 => [*x, *y, *w, *h],
                _ => return Err(invalid("viewBox incorrecte")),
            }
        }
        None => {
            let dim = |k: &str| {
                root.attribute(k)
                    .and_then(|s| s.trim_end_matches("px").parse::<f64>().ok())
            };
            match (dim("width"), dim("height")) {
                (Some(w), Some(h)) if w > 0.0 && h > 0.0 => [0.0, 0.0, w, h],
                _ => return Err(invalid("viewBox absente")),
            }
        }
    };
    let mut ops = String::new();
    let mut budget = MAX_SEGMENTS;
    let st = style_of(
        root,
        Style {
            fill: true,
            stroke: false,
            stroke_width: 1.0,
            even_odd: false,
        },
    );
    walk(root, Matrix::IDENTITY, st, &mut ops, &mut budget, 0)?;
    Ok(VectorArt { view_box, ops })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_paths_quadratics_and_transforms() {
        let art = parse(
            r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 100 50">
                 <g transform="translate(10,0)"><path d="M0 0 L10 0 Q20 10 30 0 Z" fill="currentColor"/></g>
                 <path d="M0 0h5" fill="none" stroke="#000" stroke-width="2"/>
                 <script>alert(1)</script>
               </svg>"##,
        )
        .unwrap();
        assert_eq!(art.view_box, [0.0, 0.0, 100.0, 50.0]);
        assert!(art.ops.starts_with("10 0 m\n20 0 l\n"), "{}", art.ops);
        assert!(art.ops.contains(" c\nh\nf\n"));
        assert!(art.ops.contains("2 w\n0 0 m\n5 0 l\nS\n"));
        assert!(!art.ops.contains("alert"));
    }

    #[test]
    fn rejects_garbage_without_panicking() {
        for bad in [
            "",
            "<html/>",
            "<svg viewBox='0 0 0 0'/>",
            "<svg viewBox='0 0 10 10'><path d='M 0 0 L x'/></svg>",
            "<svg",
        ] {
            assert!(parse(bad).is_err(), "{bad}");
        }
    }
}
