/**
 * Texte → contours vectoriels (sans dépendance au navigateur, testable).
 */
import type { Font, Glyph } from "opentype.js/dist/opentype.mjs";

export interface Outline {
  d: string;
  x1: number;
  y1: number;
  x2: number;
  y2: number;
}

/**
 * Mise en page glyphe par glyphe (avance et crénage, sans substitution
 * contextuelle). Repli pour les polices dont opentype.js ne sait pas lire
 * certaines tables (Great Vibes, par exemple).
 */
export function layoutGlyphs(font: Font, text: string, size: number): Outline {
  const scale = size / font.unitsPerEm;
  let x = 0;
  const parts: string[] = [];
  const box = { x1: Infinity, y1: Infinity, x2: -Infinity, y2: -Infinity };
  let prev: Glyph | null = null;
  for (const ch of text) {
    const g = font.charToGlyph(ch);
    if (prev) x += font.getKerningValue(prev, g) * scale;
    const p = g.getPath(x, 0, size);
    const bb = p.getBoundingBox();
    if (bb.x2 > bb.x1) {
      parts.push(p.toPathData(2));
      box.x1 = Math.min(box.x1, bb.x1);
      box.y1 = Math.min(box.y1, bb.y1);
      box.x2 = Math.max(box.x2, bb.x2);
      box.y2 = Math.max(box.y2, bb.y2);
    }
    x += (g.advanceWidth ?? 0) * scale;
    prev = g;
  }
  return { d: parts.join(""), ...box };
}

export function outline(font: Font, text: string, size: number): Outline {
  try {
    const p = font.getPath(text, 0, 0, size);
    const bb = p.getBoundingBox();
    return { d: p.toPathData(2), ...bb };
  } catch {
    return layoutGlyphs(font, text, size);
  }
}

