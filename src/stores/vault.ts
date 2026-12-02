/**
 * Bibliothèque de signatures côté interface. Les SVG déchiffrés ne vivent
 * qu'en mémoire et sont oubliés au verrouillage.
 */
import { create } from "zustand";

import { bridge, type ItemKind, type ItemMeta, type VaultStatus } from "@/lib/bridge";

interface VaultStore {
  status: VaultStatus | null;
  items: ItemMeta[];
  svgs: Record<string, string>;
  lastUsed: string | null;
  refresh: () => Promise<void>;
  unlock: (password?: string) => Promise<void>;
  lock: () => Promise<void>;
  forget: () => void;
  svg: (id: string) => Promise<string>;
  add: (item: { kind: ItemKind; name: string; svg: string; ink: string; favorite: boolean }) => Promise<ItemMeta>;
  update: (id: string, patch: Parameters<typeof bridge.vaultUpdate>[1]) => Promise<void>;
  duplicate: (id: string, suffix: string) => Promise<void>;
  remove: (id: string) => Promise<void>;
  reorder: (order: string[]) => Promise<void>;
  markUsed: (id: string) => void;
}

const LAST_USED_KEY = "laboitepdf.lastSignature";

export const useVault = create<VaultStore>((set, get) => ({
  status: null,
  items: [],
  svgs: {},
  lastUsed: (() => {
    try {
      return localStorage.getItem(LAST_USED_KEY);
    } catch {
      return null;
    }
  })(),
  refresh: async () => {
    const status = await bridge.vaultStatus();
    set({ status });
    if (!status.locked) set({ items: await bridge.vaultList() });
  },
  unlock: async (password) => {
    await bridge.vaultUnlock(password);
    await get().refresh();
  },
  lock: async () => {
    await bridge.vaultLock();
    get().forget();
    await get().refresh();
  },
  forget: () => {
    set({ items: [], svgs: {} });
  },
  svg: async (id) => {
    const cached = get().svgs[id];
    if (cached) return cached;
    const svg = await bridge.vaultGet(id);
    set((s) => ({ svgs: { ...s.svgs, [id]: svg } }));
    return svg;
  },
  add: async ({ kind, name, svg, ink, favorite }) => {
    const meta = await bridge.vaultAdd({ kind, name, svg, attrs: { ink }, favorite });
    set((s) => ({ items: [...s.items, meta], svgs: { ...s.svgs, [meta.id]: svg } }));
    return meta;
  },
  update: async (id, patch) => {
    const meta = await bridge.vaultUpdate(id, patch);
    set((s) => ({ items: s.items.map((m) => (m.id === id ? meta : m)) }));
  },
  duplicate: async (id, suffix) => {
    await bridge.vaultDuplicate(id, suffix);
    set({ items: await bridge.vaultList() });
  },
  remove: async (id) => {
    await bridge.vaultDelete(id);
    set((s) => ({
      items: s.items.filter((m) => m.id !== id),
      svgs: Object.fromEntries(Object.entries(s.svgs).filter(([k]) => k !== id)),
    }));
  },
  reorder: async (order) => {
    set((s) => ({
      items: order.map((id) => s.items.find((m) => m.id === id)).filter((m): m is ItemMeta => !!m),
    }));
    await bridge.vaultReorder(order);
  },
  markUsed: (id) => {
    try {
      localStorage.setItem(LAST_USED_KEY, id);
    } catch {
      // Préférence non conservée : sans conséquence.
    }
    set({ lastUsed: id });
    void bridge.vaultTouch(id).catch(() => undefined);
  },
}));
