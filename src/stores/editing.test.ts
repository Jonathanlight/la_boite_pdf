import { beforeEach, describe, expect, it } from "vitest";

import { layerSvg, newLayer, toEditOptions, useEditing } from "./editing";

describe("calques de l'éditeur", () => {
  beforeEach(() => {
    useEditing.getState().reset();
  });

  it("annule, rétablit et réordonne", () => {
    const s = useEditing.getState;
    const a = newLayer("rect", 1, 0.1, 0.1, 50, 20);
    const b = newLayer("ellipse", 1, 0.2, 0.2, 50, 20);
    s().add(a);
    s().add(b);
    s().reorder(b.id, -Infinity);
    expect(s().layers.map((l) => l.id)).toEqual([b.id, a.id]);
    s().undo();
    expect(s().layers.map((l) => l.id)).toEqual([a.id, b.id]);
    s().redo();
    expect(s().layers[0]?.id).toBe(b.id);
    s().remove(a.id);
    expect(s().layers).toHaveLength(1);
    s().undo();
    expect(s().layers).toHaveLength(2);
  });

  it("convertit les calques en options de l'outil edit", () => {
    const text = { ...newLayer("text", 2, 0.1, 0.2, 200, 40), text: "Bonjour", bold: true };
    const empty = newLayer("text", 1, 0, 0, 10, 10);
    const mark = { ...newLayer("highlight", 1, 0, 0, 100, 12), opacity: 0.6 };
    const opts = toEditOptions([text, empty, mark]);
    expect(opts.placements).toHaveLength(2);
    expect(opts.placements[0]).toMatchObject({ pages: { kind: "page", page: 2 }, content: { type: "text_box", text: "Bonjour", bold: true } });
    expect(opts.placements[1]).toMatchObject({ multiply: true, opacity: 0.6, content: { type: "svg", keep_colors: true } });
  });

  it("dessine les formes à leur taille en points", () => {
    const arrow = { ...newLayer("arrow", 1, 0, 0, 80, 40), color: "#112233" };
    const svg = layerSvg(arrow);
    expect(svg).toContain('viewBox="0 0 80 40"');
    expect(svg).toContain("<polygon");
    expect(svg).toContain('stroke="#112233"');
    const draw = { ...newLayer("draw", 1, 0, 0, 10, 10), points: [[0, 0], [1, 1]] as [number, number][] };
    expect(layerSvg(draw)).toContain('d="M0 0L10 10"');
  });
});
