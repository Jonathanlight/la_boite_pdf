/**
 * Tracé manuscrit : perfect-freehand transforme une suite de points (avec
 * pression si le stylet la fournit) en contour rempli, d'épaisseur variable
 * selon la vitesse.
 */
import { getStroke } from "perfect-freehand";

import { wrapSvg, type Box } from "./svg";

export interface Point {
  x: number;
  y: number;
  pressure: number;
}

export interface Stroke {
  points: Point[];
  /** Le stylet fournit une vraie pression. */
  pen: boolean;
}

export interface PenSettings {
  size: number;
  /** 0 à 1 : lissage du tracé. */
  smoothing: number;
}

function outline(stroke: Stroke, s: PenSettings): number[][] {
  return getStroke(
    stroke.points.map((p) => [p.x, p.y, p.pressure]),
    {
      size: s.size,
      thinning: 0.6,
      smoothing: s.smoothing,
      streamline: s.smoothing * 0.8,
      simulatePressure: !stroke.pen,
      last: true,
    },
  );
}

/** Contour → chemin SVG en courbes quadratiques (rendu lisse). */
function pathData(points: number[][]): string {
  if (points.length < 2) return "";
  const f = (n: number) => (Math.round(n * 100) / 100).toString();
  const [first] = points;
  if (!first) return "";
  let d = `M${f(first[0] ?? 0)} ${f(first[1] ?? 0)}`;
  for (let i = 0; i < points.length; i++) {
    const a = points[i];
    const b = points[(i + 1) % points.length];
    if (!a || !b) continue;
    const mx = ((a[0] ?? 0) + (b[0] ?? 0)) / 2;
    const my = ((a[1] ?? 0) + (b[1] ?? 0)) / 2;
    d += `Q${f(a[0] ?? 0)} ${f(a[1] ?? 0)} ${f(mx)} ${f(my)}`;
  }
  return `${d}Z`;
}

export function strokePath(stroke: Stroke, s: PenSettings): string {
  return pathData(outline(stroke, s));
}

/** SVG final, recadré au plus près du dessin. */
export function strokesToSvg(strokes: Stroke[], s: PenSettings): string | null {
  const outlines = strokes.map((st) => outline(st, s)).filter((o) => o.length > 2);
  if (outlines.length === 0) return null;
  let x0 = Infinity;
  let y0 = Infinity;
  let x1 = -Infinity;
  let y1 = -Infinity;
  for (const o of outlines) {
    for (const [x = 0, y = 0] of o) {
      x0 = Math.min(x0, x);
      y0 = Math.min(y0, y);
      x1 = Math.max(x1, x);
      y1 = Math.max(y1, y);
    }
  }
  const box: Box = { x: x0, y: y0, w: Math.max(1, x1 - x0), h: Math.max(1, y1 - y0) };
  return wrapSvg(outlines.map(pathData), box, s.size);
}
