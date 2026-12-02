/**
 * Éléments posés sur le document en cours de signature, avec annuler /
 * rétablir. Les positions suivent le format de l'outil Rust `sign` :
 * coin haut-gauche en fraction de la page affichée, taille en points.
 */
import { create } from "zustand";

export type ElementContent =
  | { type: "svg"; svg: string; color: string }
  | { type: "text"; text: string; color: string };

export type ElementRole = "signature" | "initials" | "stamp" | "date" | "name" | "text" | "approved" | "checkbox";

export interface PlacedElement {
  id: string;
  role: ElementRole;
  /** Page d'origine (à partir de 1). */
  page: number;
  /** Sur toutes les pages, sauf `exclude`. */
  allPages: boolean;
  exclude: number[];
  x: number;
  y: number;
  width: number;
  height: number;
  rotation: number;
  content: ElementContent;
  /** Élément de la bibliothèque d'origine, le cas échéant. */
  itemId?: string;
  /** Format de date choisi (éléments « date »). */
  dateFormat?: string;
}

interface SigningState {
  elements: PlacedElement[];
  past: PlacedElement[][];
  future: PlacedElement[][];
  selected: string | null;
  /** Ajoute une étape d'historique, puis applique. */
  commit: (next: PlacedElement[]) => void;
  /** Modification continue (glisser) : sans historique, voir `begin`. */
  live: (next: PlacedElement[]) => void;
  /** Mémorise l'état avant un geste continu. */
  begin: () => void;
  add: (el: PlacedElement) => void;
  patch: (id: string, patch: Partial<PlacedElement>) => void;
  remove: (id: string) => void;
  select: (id: string | null) => void;
  undo: () => void;
  redo: () => void;
  reset: () => void;
}

const LIMIT = 100;

export const useSigning = create<SigningState>((set, get) => ({
  elements: [],
  past: [],
  future: [],
  selected: null,
  commit: (next) => {
    set((s) => ({ past: [...s.past, s.elements].slice(-LIMIT), future: [], elements: next }));
  },
  live: (next) => {
    set({ elements: next });
  },
  begin: () => {
    set((s) => ({ past: [...s.past, s.elements].slice(-LIMIT), future: [] }));
  },
  add: (el) => {
    get().commit([...get().elements, el]);
    set({ selected: el.id });
  },
  patch: (id, patch) => {
    get().commit(get().elements.map((e) => (e.id === id ? { ...e, ...patch } : e)));
  },
  remove: (id) => {
    get().commit(get().elements.filter((e) => e.id !== id));
    if (get().selected === id) set({ selected: null });
  },
  select: (id) => {
    set({ selected: id });
  },
  undo: () => {
    const { past, elements, future } = get();
    const prev = past[past.length - 1];
    if (!prev) return;
    set({ past: past.slice(0, -1), future: [elements, ...future], elements: prev });
  },
  redo: () => {
    const { past, elements, future } = get();
    const [next, ...rest] = future;
    if (!next) return;
    set({ past: [...past, elements], future: rest, elements: next });
  },
  reset: () => {
    set({ elements: [], past: [], future: [], selected: null });
  },
}));

/** Options JSON de l'outil Rust `sign`. */
export function toSignOptions(elements: PlacedElement[], incremental: boolean) {
  return {
    incremental,
    placements: elements.map((e) => ({
      pages: e.allPages ? { kind: "all", exclude: e.exclude } : { kind: "page", page: e.page },
      x: e.x,
      y: e.y,
      width: e.width,
      height: e.height,
      rotation: e.rotation,
      content: e.content,
    })),
  };
}

export function newId(): string {
  return crypto.randomUUID();
}
