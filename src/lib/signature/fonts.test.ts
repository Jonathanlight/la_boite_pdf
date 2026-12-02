import { readFileSync } from "node:fs";

import { parse } from "opentype.js/dist/opentype.mjs";
import { describe, expect, it } from "vitest";

import { outline } from "./fonts-core";

const FONTS = ["allura", "caveat", "dancing-script", "great-vibes", "homemade-apple", "kalam", "mrs-saint-delafield", "sacramento"];

function load(name: string) {
  const b = readFileSync(`node_modules/@fontsource/${name}/files/${name}-latin-400-normal.woff`);
  return parse(b.buffer.slice(b.byteOffset, b.byteOffset + b.byteLength));
}

describe("signatures tapées", () => {
  it.each(FONTS)("%s produit des contours pour un texte accentué", (name) => {
    const o = outline(load(name), "Jonathan Kablan, Lu et approuvé", 100);
    expect(o.x2 - o.x1).toBeGreaterThan(300);
    expect(o.d.length).toBeGreaterThan(100);
  });
});
