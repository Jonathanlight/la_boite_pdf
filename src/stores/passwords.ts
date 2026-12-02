/**
 * Mots de passe des PDF protégés, gardés en mémoire pour la session
 * seulement : jamais persistés, jamais journalisés.
 */
import { create } from "zustand";

interface Pending {
  path: string;
  wrong: boolean;
  resolve: (password: string | null) => void;
}

interface PasswordsState {
  known: Map<string, string>;
  pending: Pending[];
  /** Affiche la modale et attend la saisie (ou `null` si l'utilisateur renonce). */
  request: (path: string, wrong: boolean) => Promise<string | null>;
  answer: (password: string | null) => void;
  get: (path: string) => string | undefined;
}

export const usePasswords = create<PasswordsState>((set, get) => ({
  known: new Map(),
  pending: [],
  request: (path, wrong) =>
    new Promise((resolve) => {
      set((s) => ({ pending: [...s.pending, { path, wrong, resolve }] }));
    }),
  answer: (password) => {
    const [current, ...rest] = get().pending;
    if (!current) return;
    if (password !== null) {
      const known = new Map(get().known);
      known.set(current.path, password);
      set({ known });
    }
    set({ pending: rest });
    current.resolve(password);
  },
  get: (path) => get().known.get(path),
}));
