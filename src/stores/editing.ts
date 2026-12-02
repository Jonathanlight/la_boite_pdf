/**
 * Calques de l'éditeur PDF (texte, images, formes, dessin, surlignage),
 * avec annuler / rétablir. Même repère que l'outil Rust `sign` : coin
 * haut-gauche en fraction de la page affichée, taille en points.
 */
import { create } from "zustand";

export type LayerKind = "text" | "image" | "rect" | "ellipse" | "line" | "arrow" | "draw" | "highlight";
export type FontFamily = "helvetica" | "times" | "courier";
export type TextAlign = "left" | "center" | "right";

export interface Layer {
  id: string;
  kind: LayerKind;
  page: number;
  x: number;
  y: number;
  width: number;
  height: number;
  rotation: number;
  /** De 0 à 1. */
  opacity: number;
  /** Texte, trait ou surlignage. */
  color: string;
  /** Remplissage des formes (`null` : aucun). */
  fill: string | null;
  strokeWidth: number;
  text: string;
  family: FontFamily;
  bold: boolean;
  italic: boolean;
  size: number;
  align: TextAlign;
  /** Tracé à main levée, en fractions du cadre. */
  points: [number, number][];
  /** Image : chemin du fichier (vérifié par Rust). */
  path: string;
  /** Pour les lignes et flèches : du coin haut-droit au coin bas-gauche. */
  flip: boolean;
}

interface EditingState {
  layers: Layer[];
  past: Layer[][];
  future: Layer[][];
  selected: string | null;
  commit: (next: Layer[]) => void;
  live: (next: Layer[]) => void;
  begin: () => void;
  add: (layer: Layer) => void;
  patch: (id: string, patch: Partial<Layer>) => void;
  remove: (id: string) => void;
  /** Avance (+1) ou recule (-1) d'un cran, ou au premier / dernier plan (±Infinity). */
  reorder: (id: string, delta: number) => void;
  select: (id: string | null) => void;
  undo: () => void;
  redo: () => void;
  reset: () => void;
}

const LIMIT = 100;

export const useEditing = create<EditingState>((set, get) => ({
  layers: [],
  past: [],
  future: [],
  selected: null,
  commit: (next) => {
    set((s) => ({ past: [...s.past, s.layers].slice(-LIMIT), future: [], layers: next }));
  },
  live: (next) => {
    set({ layers: next });
  },
  begin: () => {
    set((s) => ({ past: [...s.past, s.layers].slice(-LIMIT), future: [] }));
  },
  add: (layer) => {
    get().commit([...get().layers, layer]);
    set({ selected: layer.id });
  },
  patch: (id, patch) => {
    get().commit(get().layers.map((l) => (l.id === id ? { ...l, ...patch } : l)));
  },
  remove: (id) => {
    get().commit(get().layers.filter((l) => l.id !== id));
    if (get().selected === id) set({ selected: null });
  },
  reorder: (id, delta) => {
    const layers = [...get().layers];
    const from = layers.findIndex((l) => l.id === id);
    const layer = layers[from];
    if (!layer) return;
    const to = Math.max(0, Math.min(layers.length - 1, delta === Infinity ? layers.length - 1 : delta === -Infinity ? 0 : from + delta));
    if (to === from) return;
    layers.splice(from, 1);
    layers.splice(to, 0, layer);
    get().commit(layers);
  },
  select: (id) => {
    set({ selected: id });
  },
  undo: () => {
    const { past, layers, future } = get();
    const prev = past[past.length - 1];
    if (!prev) return;
    set({ past: past.slice(0, -1), future: [layers, ...future], layers: prev });
  },
  redo: () => {
    const { past, layers, future } = get();
    const [next, ...rest] = future;
    if (!next) return;
    set({ past: [...past, layers], future: rest, layers: next });
  },
  reset: () => {
    set({ layers: [], past: [], future: [], selected: null });
  },
}));

export function newLayer(kind: LayerKind, page: number, x: number, y: number, width: number, height: number): Layer {
  return {
    id: crypto.randomUUID(),
    kind,
    page,
    x,
    y,
    width,
    height,
    rotation: 0,
    opacity: kind === "highlight" ? 0.6 : 1,
    color: kind === "highlight" ? "#FFE600" : kind === "text" ? "#17181C" : "#C0392B",
    fill: null,
    strokeWidth: 2,
    text: "",
    family: "helvetica",
    bold: false,
    italic: false,
    size: 14,
    align: "left",
    points: [],
    path: "",
    flip: false,
  };
}

const n = (v: number) => Math.round(v * 100) / 100;

/**
 * Dessin SVG d'un calque vectoriel, dans un repère égal à sa taille en
 * points (l'épaisseur du trait est donc en points). Sert à l'aperçu et à
 * Rust (`keep_colors`).
 */
export function layerSvg(l: Layer): string {
  const w = Math.max(1, l.width);
  const h = Math.max(1, l.height);
  const sw = Math.max(0.5, l.strokeWidth);
  const stroke = `stroke="${l.color}" stroke-width="${n(sw)}"`;
  const fill = l.fill ? `fill="${l.fill}"` : `fill="none"`;
  const [x1, y1, x2, y2] = l.flip ? [w - sw, sw, sw, h - sw] : [sw, sw, w - sw, h - sw];
  let body = "";
  switch (l.kind) {
    case "rect":
      body = `<rect x="${n(sw / 2)}" y="${n(sw / 2)}" width="${n(Math.max(0.1, w - sw))}" height="${n(Math.max(0.1, h - sw))}" ${fill} ${stroke}/>`;
      break;
    case "ellipse":
      body = `<ellipse cx="${n(w / 2)}" cy="${n(h / 2)}" rx="${n(Math.max(0.1, (w - sw) / 2))}" ry="${n(Math.max(0.1, (h - sw) / 2))}" ${fill} ${stroke}/>`;
      break;
    case "line":
      body = `<line x1="${n(x1)}" y1="${n(y1)}" x2="${n(x2)}" y2="${n(y2)}" fill="none" ${stroke} stroke-linecap="round"/>`;
      break;
    case "arrow": {
      const len = Math.hypot(x2 - x1, y2 - y1) || 1;
      const [ux, uy] = [(x2 - x1) / len, (y2 - y1) / len];
      const head = Math.min(len * 0.5, 6 + sw * 3);
      const bx = x2 - ux * head;
      const by = y2 - uy * head;
      const [px, py] = [-uy * head * 0.5, ux * head * 0.5];
      body =
        `<line x1="${n(x1)}" y1="${n(y1)}" x2="${n(bx)}" y2="${n(by)}" fill="none" ${stroke} stroke-linecap="round"/>` +
        `<polygon points="${n(x2)},${n(y2)} ${n(bx + px)},${n(by + py)} ${n(bx - px)},${n(by - py)}" fill="${l.color}" stroke="none"/>`;
      break;
    }
    case "draw": {
      const pts = l.points.map(([px, py]) => `${n(px * w)} ${n(py * h)}`);
      const d = pts.length > 0 ? `M${pts.join("L")}` : "";
      body = `<path d="${d}" fill="none" ${stroke} stroke-linecap="round" stroke-linejoin="round"/>`;
      break;
    }
    case "highlight":
      body = `<rect width="${n(w)}" height="${n(h)}" fill="${l.color}" stroke="none"/>`;
      break;
    default:
      break;
  }
  return `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 ${n(w)} ${n(h)}">${body}</svg>`;
}

/** Options JSON de l'outil Rust `edit`, calques dans l'ordre d'empilement. */
export function toEditOptions(layers: Layer[]) {
  return {
    incremental: false,
    placements: layers
      .filter((l) => (l.kind === "text" ? l.text.trim() !== "" : l.kind === "image" ? l.path !== "" : true))
      .map((l) => {
        const base = {
          pages: { kind: "page", page: l.page },
          x: l.x,
          y: l.y,
          width: l.width,
          height: l.height,
          rotation: l.rotation,
          opacity: l.opacity < 1 ? l.opacity : null,
          multiply: l.kind === "highlight",
        };
        if (l.kind === "text") {
          return { ...base, content: { type: "text_box", text: l.text, family: l.family, bold: l.bold, italic: l.italic, size: l.size, color: l.color, align: l.align } };
        }
        if (l.kind === "image") return { ...base, content: { type: "image", path: l.path } };
        return { ...base, content: { type: "svg", svg: layerSvg(l), color: l.color, keep_colors: true } };
      }),
  };
}

export const CSS_FONTS: Record<FontFamily, string> = {
  helvetica: "Helvetica, Arial, sans-serif",
  times: "'Times New Roman', Times, serif",
  courier: "'Courier New', Courier, monospace",
};
