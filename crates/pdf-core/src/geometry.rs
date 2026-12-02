//! Passage entre l'espace « affiché » d'une page (ce que voit l'utilisateur :
//! origine en haut à gauche, rotation de la page appliquée, en points) et
//! l'espace utilisateur PDF (origine en bas à gauche de la page non tournée).

use lopdf::{Document, Object, ObjectId};

use crate::document::{inherited_attr, page_rotation};

/// Matrice affine PDF `[a b c d e f]` : `x' = a·x + c·y + e`, `y' = b·x + d·y + f`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Matrix(pub [f64; 6]);

impl Matrix {
    pub const IDENTITY: Matrix = Matrix([1.0, 0.0, 0.0, 1.0, 0.0, 0.0]);

    pub fn translate(tx: f64, ty: f64) -> Self {
        Matrix([1.0, 0.0, 0.0, 1.0, tx, ty])
    }

    pub fn scale(sx: f64, sy: f64) -> Self {
        Matrix([sx, 0.0, 0.0, sy, 0.0, 0.0])
    }

    /// Rotation de `deg` degrés dans le sens trigonométrique du repère
    /// courant (horaire à l'écran si l'axe y pointe vers le bas).
    pub fn rotate(deg: f64) -> Self {
        let (s, c) = deg.to_radians().sin_cos();
        Matrix([c, s, -s, c, 0.0, 0.0])
    }

    /// `self` puis `next` : un point passe d'abord par `self`.
    pub fn then(self, next: Matrix) -> Matrix {
        let [a, b, c, d, e, f] = self.0;
        let [a2, b2, c2, d2, e2, f2] = next.0;
        Matrix([
            a * a2 + b * c2,
            a * b2 + b * d2,
            c * a2 + d * c2,
            c * b2 + d * d2,
            e * a2 + f * c2 + e2,
            e * b2 + f * d2 + f2,
        ])
    }

    pub fn apply(&self, x: f64, y: f64) -> (f64, f64) {
        let [a, b, c, d, e, f] = self.0;
        (a * x + c * y + e, b * x + d * y + f)
    }

    pub fn invert(&self) -> Option<Matrix> {
        let [a, b, c, d, e, f] = self.0;
        let det = a * d - b * c;
        if det.abs() < 1e-12 {
            return None;
        }
        let (ia, ib, ic, id) = (d / det, -b / det, -c / det, a / det);
        Some(Matrix([
            ia,
            ib,
            ic,
            id,
            -(e * ia + f * ic),
            -(e * ib + f * id),
        ]))
    }
}

/// Géométrie d'une page telle qu'affichée.
#[derive(Debug, Clone, Copy)]
pub struct PageGeometry {
    /// Largeur et hauteur affichées, en points.
    pub width: f64,
    pub height: f64,
    /// Affiché → espace utilisateur PDF.
    pub display_to_user: Matrix,
}

fn read_box(doc: &Document, page: ObjectId, key: &[u8]) -> Option<[f64; 4]> {
    let obj = inherited_attr(doc, page, key)?;
    let arr = match obj {
        Object::Array(a) => a,
        Object::Reference(id) => doc.get_object(*id).ok()?.as_array().ok()?,
        _ => return None,
    };
    let n: Vec<f64> = arr
        .iter()
        .filter_map(|o| o.as_float().ok().map(f64::from))
        .collect();
    if n.len() != 4 {
        return None;
    }
    Some([
        n[0].min(n[2]),
        n[1].min(n[3]),
        n[0].max(n[2]),
        n[1].max(n[3]),
    ])
}

pub fn page_geometry(doc: &Document, page: ObjectId) -> PageGeometry {
    let [x0, y0, x1, y1] = read_box(doc, page, b"CropBox")
        .or_else(|| read_box(doc, page, b"MediaBox"))
        .unwrap_or([0.0, 0.0, 612.0, 792.0]);
    let (w, h) = (x1 - x0, y1 - y0);
    // (u, v) : coordonnées affichées, origine en haut à gauche.
    let (width, height, m) = match page_rotation(doc, page) {
        90 => (h, w, Matrix([0.0, 1.0, 1.0, 0.0, x0, y0])),
        180 => (w, h, Matrix([-1.0, 0.0, 0.0, 1.0, x1, y0])),
        270 => (h, w, Matrix([0.0, -1.0, -1.0, 0.0, x1, y1])),
        _ => (w, h, Matrix([1.0, 0.0, 0.0, -1.0, x0, y1])),
    };
    PageGeometry {
        width,
        height,
        display_to_user: m,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: (f64, f64), b: (f64, f64)) -> bool {
        (a.0 - b.0).abs() < 1e-9 && (a.1 - b.1).abs() < 1e-9
    }

    #[test]
    fn composition_and_inverse() {
        let m = Matrix::translate(10.0, 5.0)
            .then(Matrix::rotate(30.0))
            .then(Matrix::scale(2.0, 3.0));
        let p = m.apply(1.5, -2.0);
        let back = m.invert().unwrap().apply(p.0, p.1);
        assert!(close(back, (1.5, -2.0)));
    }

    /// Le coin haut-gauche affiché d'une page tournée de 90° est le coin
    /// bas-gauche de la page non tournée.
    #[test]
    fn rotated_corners() {
        let w = 595.0;
        let h = 842.0;
        let cases = [
            (Matrix([1.0, 0.0, 0.0, -1.0, 0.0, h]), (0.0, h)),
            (Matrix([0.0, 1.0, 1.0, 0.0, 0.0, 0.0]), (0.0, 0.0)),
            (Matrix([-1.0, 0.0, 0.0, 1.0, w, 0.0]), (w, 0.0)),
            (Matrix([0.0, -1.0, -1.0, 0.0, w, h]), (w, h)),
        ];
        for (m, expected) in cases {
            assert!(close(m.apply(0.0, 0.0), expected));
        }
    }
}
