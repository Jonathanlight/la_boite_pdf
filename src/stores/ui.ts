/**
 * Navigation et préférences d'affichage. Les préférences (thème, fichiers
 * récents) sont gardées dans localStorage ; le passage aux préférences
 * persistantes côté Rust est prévu au J8.
 */
import { create } from "zustand";

import type { CategoryFilter } from "@/tools/catalog";

export type Screen =
  | { name: "home" }
  | { name: "tool"; toolId: string }
  | { name: "viewer"; path: string };

export type ThemePref = "system" | "light" | "dark";

const RECENTS_KEY = "laboitepdf.recents";
const THEME_KEY = "laboitepdf.theme";
const MAX_RECENTS = 8;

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
  go: (screen: Screen) => void;
  setCategory: (c: CategoryFilter) => void;
  setQuery: (q: string) => void;
  setTheme: (t: ThemePref) => void;
  addRecent: (path: string) => void;
}

export const useUi = create<UiState>((set) => ({
  screen: { name: "home" },
  category: "all",
  query: "",
  theme: load<ThemePref>(THEME_KEY, "system"),
  recents: load<string[]>(RECENTS_KEY, []),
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
    set((s) => {
      const recents = [path, ...s.recents.filter((p) => p !== path)].slice(0, MAX_RECENTS);
      save(RECENTS_KEY, recents);
      return { recents };
    });
  },
}));

export function baseName(path: string): string {
  return path.split(/[\\/]/).pop() ?? path;
}
