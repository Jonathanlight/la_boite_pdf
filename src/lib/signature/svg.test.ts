import { describe, expect, it } from "vitest";

import { colorSvg, svgDataUrl, wrapSvg } from "./svg";

const root = (svg: string) => /<svg\b[^>]*>/.exec(svg)?.[0] ?? "";

describe("aperçu des signatures", () => {
  it("donne un seul fill à la racine, à la couleur d'encre", () => {
    const svg = wrapSvg(["M0 0L10 10"], { x: 0, y: 0, w: 10, h: 10 });
    const colored = colorSvg(svg, "#1D4ED8");
    expect(root(colored).match(/\sfill="/g)).toHaveLength(1);
    expect(root(colored)).toContain('fill="#1D4ED8"');
    expect(colored).not.toContain("currentColor");
  });

  it("ajoute la couleur à un SVG sans fill", () => {
    const colored = colorSvg('<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1 1"><path d="M0 0"/></svg>', "#000");
    expect(root(colored).match(/\sfill="/g)).toHaveLength(1);
  });

  it("encode l'URL d'image", () => {
    expect(svgDataUrl(wrapSvg(["M0 0"], { x: 0, y: 0, w: 1, h: 1 }), "#000")).toMatch(/^data:image\/svg\+xml;charset=utf-8,%3Csvg/);
  });
});
