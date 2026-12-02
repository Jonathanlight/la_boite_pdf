/**
 * Polices manuscrites embarquées (OFL ou Apache 2.0, aucune requête
 * réseau). Le texte tapé est converti en contours vectoriels avec
 * opentype.js : la signature ne dépend plus de la police une fois créée.
 */
import "@fontsource/allura";
import "@fontsource/caveat";
import "@fontsource/dancing-script";
import "@fontsource/great-vibes";
import "@fontsource/homemade-apple";
import "@fontsource/kalam";
import "@fontsource/mrs-saint-delafield";
import "@fontsource/sacramento";
import allura from "@fontsource/allura/files/allura-latin-400-normal.woff?url";
import caveat from "@fontsource/caveat/files/caveat-latin-400-normal.woff?url";
import dancing from "@fontsource/dancing-script/files/dancing-script-latin-400-normal.woff?url";
import greatVibes from "@fontsource/great-vibes/files/great-vibes-latin-400-normal.woff?url";
import homemade from "@fontsource/homemade-apple/files/homemade-apple-latin-400-normal.woff?url";
import kalam from "@fontsource/kalam/files/kalam-latin-400-normal.woff?url";
import mrsSaint from "@fontsource/mrs-saint-delafield/files/mrs-saint-delafield-latin-400-normal.woff?url";
import sacramento from "@fontsource/sacramento/files/sacramento-latin-400-normal.woff?url";
import { parse, type Font } from "opentype.js/dist/opentype.mjs";

import { outline } from "./fonts-core";
import { wrapSvg } from "./svg";

export interface HandFont {
  id: string;
  label: string;
  family: string;
  url: string;
  /** Taille relative, pour un rendu homogène entre polices. */
  scale: number;
}

export const HAND_FONTS: HandFont[] = [
  { id: "caveat", label: "Caveat", family: "Caveat", url: caveat, scale: 1 },
  { id: "dancing", label: "Dancing Script", family: "Dancing Script", url: dancing, scale: 0.95 },
  { id: "great-vibes", label: "Great Vibes", family: "Great Vibes", url: greatVibes, scale: 1.05 },
  { id: "sacramento", label: "Sacramento", family: "Sacramento", url: sacramento, scale: 1.15 },
  { id: "allura", label: "Allura", family: "Allura", url: allura, scale: 1.1 },
  { id: "homemade", label: "Homemade Apple", family: "Homemade Apple", url: homemade, scale: 0.75 },
  { id: "kalam", label: "Kalam", family: "Kalam", url: kalam, scale: 0.85 },
  { id: "mrs-saint", label: "Mrs Saint Delafield", family: "Mrs Saint Delafield", url: mrsSaint, scale: 1.25 },
];

const cache = new Map<string, Promise<Font>>();

function loadFont(f: HandFont): Promise<Font> {
  let p = cache.get(f.id);
  if (!p) {
    p = fetch(f.url)
      .then((r) => r.arrayBuffer())
      .then(parse);
    p.catch(() => cache.delete(f.id));
    cache.set(f.id, p);
  }
  return p;
}

/** Texte → SVG en contours, avec la police choisie. */
export async function textToSvg(text: string, fontId: string): Promise<string | null> {
  const f = HAND_FONTS.find((x) => x.id === fontId) ?? HAND_FONTS[0];
  if (!f || !text.trim()) return null;
  const font = await loadFont(f);
  const o = outline(font, text.trim(), 100 * f.scale);
  if (!(o.x2 > o.x1 && o.y2 > o.y1)) return null;
  return wrapSvg([o.d], { x: o.x1, y: o.y1, w: o.x2 - o.x1, h: o.y2 - o.y1 }, 4);
}
