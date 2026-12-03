/**
 * Navigation et préférences d'affichage. Le thème est gardé dans
 * localStorage ; les fichiers récents sont tenus par Rust (ils
 * alimentent la liste des fichiers autorisés).
 */
import { create } from "zustand";

import { bridge, type Prefs } from "@/lib/bridge";

import type { CategoryFilter } from "@/tools/catalog";

export type Screen =
  | { name: "home" }
  | { name: "tool"; toolId: string; files?: string[] }
  | { name: "sign"; path: string }
  | { name: "organize"; path: string }
  | { name: "edit"; path: string }
  | { name: "forms"; path: string }
  | { name: "redact"; path: string }
  | { name: "compare"; oldPath: string; newPath: string }
  | { name: "library" }
  | { name: "html" }
  | { name: "workflows" }
  | { name: "scan" }
  | { name: "assistant"; path: string | null };

export type ThemePref = "system" | "light" | "dark";

const THEME_KEY = "laboitepdf.theme";

function load<T>(key: string, fallback: T): T {
  try {
    const raw = localStorage.getItem(key);
    return raw ? (JSON.parse(raw) as T) : fallback;
  } catch {
    return fallback;
  }
}

function save(key: string, value: unknown) {
  try {
    localStorage.setItem(key, JSON.stringify(value));
  } catch {
    // Stockage indisponible : la préférence reste valable pour la session.
  }
}

export function applyTheme(pref: ThemePref) {
  const root = document.documentElement;
  if (pref === "system") root.removeAttribute("data-theme");
  else root.setAttribute("data-theme", pref);
}

interface UiState {
  screen: Screen;
  category: CategoryFilter;
  query: string;
  theme: ThemePref;
  recents: string[];
  /** Fichiers ouverts avec l'app (« Ouvrir avec »), en attente d'une action. */
  opened: string[];
  setOpened: (files: string[]) => void;
  prefs: Prefs;
  setPrefs: (p: Prefs) => void;
  go: (screen: Screen) => void;
  setCategory: (c: CategoryFilter) => void;
  setQuery: (q: string) => void;
  setTheme: (t: ThemePref) => void;
  addRecent: (path: string) => void;
  loadRecents: () => Promise<void>;
}

export const useUi = create<UiState>((set) => ({
  screen: { name: "home" },
  category: "all",
  query: "",
  theme: load<ThemePref>(THEME_KEY, "system"),
  recents: [],
  opened: [],
  setOpened: (opened) => {
    set({ opened });
  },
  prefs: { output_dir: null, language: null, intelligence: false, auto_update: false },
  setPrefs: (prefs) => {
    set({ prefs });
  },
  go: (screen) => {
    set({ screen });
  },
  setCategory: (category) => {
    set({ category, screen: { name: "home" } });
  },
  setQuery: (query) => {
    set({ query });
  },
  setTheme: (theme) => {
    save(THEME_KEY, theme);
    applyTheme(theme);
    set({ theme });
  },
  addRecent: (path) => {
    set((s) => ({ recents: [path, ...s.recents.filter((p) => p !== path)].slice(0, 12) }));
    void bridge.addRecent(path).catch(() => undefined);
  },
  loadRecents: async () => {
    set({ recents: await bridge.recentFiles() });
  },
}));

export function baseName(path: string): string {
  return path.split(/[\\/]/).pop() ?? path;
}
