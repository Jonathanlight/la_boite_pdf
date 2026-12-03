/**
 * SVG de signature : format commun à la bibliothèque, à l'aperçu et à Rust
 * (`pdf_core::svg`). Uniquement des `<path>` remplis en `currentColor`,
 * avec une viewBox serrée.
 */

export interface Box {
  x: number;
  y: number;
  w: number;
  h: number;
}

const r = (n: number) => Math.round(n * 100) / 100;

export function wrapSvg(paths: string[], box: Box, pad = 4, evenOdd = false): string {
  const vb = [box.x - pad, box.y - pad, box.w + 2 * pad, box.h + 2 * pad].map(r).join(" ");
  const rule = evenOdd ? ' fill-rule="evenodd"' : "";
  const body = paths.map((d) => `<path${rule} d="${d}"/>`).join("");
  return `<svg xmlns="http://www.w3.org/2000/svg" viewBox="${vb}" fill="currentColor">${body}</svg>`;
}

export function viewBoxOf(svg: string): Box | null {
  const m = /viewBox="([^"]+)"/.exec(svg);
  const parts = m?.[1]?.split(/[\s,]+/).map(Number) ?? [];
  if (parts.length !== 4 || parts.some((v) => !Number.isFinite(v))) return null;
  const [x, y, w, h] = parts as [number, number, number, number];
  return w > 0 && h > 0 ? { x, y, w, h } : null;
}

/** Rapport largeur / hauteur du dessin. */
export function aspectOf(svg: string): number {
  const b = viewBoxOf(svg);
  return b ? b.w / b.h : 2.5;
}

/** URL d'image pour l'aperçu, à la couleur d'encre voulue. */
export function svgDataUrl(svg: string, color: string): string {
  return `data:image/svg+xml;charset=utf-8,${encodeURIComponent(colorSvg(svg, color))}`;
}

/**
 * Remplace l'encre par `color`. La balise racine ne reçoit qu'un seul
 * `fill` : un attribut en double rend le SVG invalide, et le navigateur
 * n'affiche alors rien.
 */
export function colorSvg(svg: string, color: string): string {
  const colored = svg.replace(/currentColor/g, color).replace(/fill="#000000"/g, `fill="${color}"`);
  return colored.replace(/<svg\b([^>]*)>/, (_, attrs: string) => `<svg${attrs.replace(/\sfill="[^"]*"/g, "")} fill="${color}">`);
}

/** Case à cocher (cochée ou non), en contours remplis. */
export function checkboxSvg(checked: boolean): string {
  const frame = "M2 2H22V22H2ZM4.5 4.5V19.5H19.5V4.5Z";
  const tick = "M6.2 12.6L8 10.8L10.6 13.4L16.4 7.6L18.2 9.4L10.6 17Z";
  const paths = checked ? [frame, tick] : [frame];
  return `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="currentColor">${paths
    .map((d) => `<path fill-rule="evenodd" d="${d}"/>`)
    .join("")}</svg>`;
}
