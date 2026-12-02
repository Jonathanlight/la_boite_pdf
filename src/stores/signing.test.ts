import { beforeEach, describe, expect, it } from "vitest";

import { toSignOptions, useSigning, type PlacedElement } from "./signing";

const el = (id: string, extra: Partial<PlacedElement> = {}): PlacedElement => ({
  id,
  role: "signature",
  page: 2,
  allPages: false,
  exclude: [],
  x: 0.1,
  y: 0.2,
  width: 120,
  height: 40,
  rotation: 0,
  content: { type: "svg", svg: "<svg/>", color: "#2440C9" },
  ...extra,
});

describe("historique de signature", () => {
  beforeEach(() => {
    useSigning.getState().reset();
  });

  it("annule et rétablit ajout, déplacement et suppression", () => {
    const s = useSigning.getState;
    s().add(el("a"));
    s().begin();
    s().live(s().elements.map((e) => ({ ...e, x: 0.5 })));
    s().live(s().elements.map((e) => ({ ...e, x: 0.6 })));
    s().remove("a");
    expect(s().elements).toHaveLength(0);

    s().undo();
    expect(s().elements[0]?.x).toBe(0.6);
    s().undo();
    // Un geste continu = une seule étape.
    expect(s().elements[0]?.x).toBe(0.1);
    s().undo();
    expect(s().elements).toHaveLength(0);
    s().redo();
    s().redo();
    expect(s().elements[0]?.x).toBe(0.6);
  });

  it("produit les options attendues par l'outil Rust", () => {
    const opts = toSignOptions([el("a"), el("b", { allPages: true, exclude: [1] })], true);
    expect(opts.incremental).toBe(true);
    expect(opts.placements[0]?.pages).toEqual({ kind: "page", page: 2 });
    expect(opts.placements[1]?.pages).toEqual({ kind: "all", exclude: [1] });
    expect(opts.placements[0]?.content).toEqual({ type: "svg", svg: "<svg/>", color: "#2440C9" });
  });
});
