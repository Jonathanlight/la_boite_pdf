/**
 * Aimantage d'un élément sur les emplacements détectés. Tout est en
 * points, dans le repère de la page affichée (origine en haut à gauche).
 */
import type { Anchor } from "@/lib/bridge";

export interface Rect {
  left: number;
  top: number;
  width: number;
  height: number;
}

export interface Snap {
  rect: Rect;
  anchor: Anchor;
}

/** Distance d'attraction, en points. */
const REACH = 12;

function anchorRect(a: Anchor, pageW: number, pageH: number): Rect {
  return { left: a.x * pageW, top: a.y * pageH, width: a.width * pageW, height: a.height * pageH };
}

function overlapX(a: Rect, b: Rect): boolean {
  return a.left < b.left + b.width && b.left < a.left + a.width;
}

export function snap(rect: Rect, anchors: Anchor[], pageW: number, pageH: number): Snap | null {
  const candidates: { snap: Snap; score: number }[] = [];
  const consider = (score: number, s: Snap) => {
    candidates.push({ snap: s, score });
  };
  const cx = rect.left + rect.width / 2;
  const cy = rect.top + rect.height / 2;

  for (const anchor of anchors) {
    const a = anchorRect(anchor, pageW, pageH);
    if (anchor.kind === "field") {
      // Centre dans le champ : l'élément s'y ajuste, proportions gardées.
      const inside = cx > a.left - REACH && cx < a.left + a.width + REACH && cy > a.top - REACH && cy < a.top + a.height + REACH;
      if (!inside) continue;
      const scale = Math.min(1, (a.width * 0.92) / rect.width, (a.height * 0.85) / rect.height);
      const w = rect.width * scale;
      const h = rect.height * scale;
      consider(0, {
        anchor,
        rect: { left: a.left + (a.width - w) / 2, top: a.top + (a.height - h) / 2, width: w, height: h },
      });
    } else if (anchor.kind === "line") {
      // Le bas de la signature repose sur le trait, en le croisant un peu.
      const target = a.top + a.height / 2 - rect.height * 0.82;
      const d = Math.abs(rect.top - target);
      if (d <= REACH && overlapX(rect, a)) consider(d, { anchor, rect: { ...rect, top: target } });
    } else {
      // Libellé : juste en dessous, aligné à gauche.
      const top = a.top + a.height + 4;
      const d = Math.hypot(rect.left - a.left, rect.top - top);
      if (d <= REACH * 2) consider(d + 1, { anchor, rect: { ...rect, left: a.left, top } });
    }
  }
  candidates.sort((a, b) => a.score - b.score);
  return candidates[0]?.snap ?? null;
}

/** Meilleur emplacement libre pour poser un nouvel élément. */
export function suggest(anchors: Anchor[], w: number, h: number, pageW: number, pageH: number): Rect | null {
  const order: Anchor["kind"][] = ["field", "line", "label"];
  for (const kind of order) {
    const a = anchors.find((x) => x.kind === kind);
    if (!a) continue;
    const r = anchorRect(a, pageW, pageH);
    const s = snap({ left: r.left + 4, top: r.top + (kind === "field" ? r.height / 2 - h / 2 : 0), width: w, height: h }, [a], pageW, pageH);
    if (s) return s.rect;
    if (kind === "line") return { left: r.left + 4, top: r.top - h * 0.82, width: w, height: h };
  }
  return null;
}
