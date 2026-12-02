import { describe, expect, it } from "vitest";

import type { Anchor } from "@/lib/bridge";

import { snap, suggest } from "./snap";

const W = 595;
const H = 842;
const line: Anchor = { kind: "line", x: 72 / W, y: 592 / H, width: 220 / W, height: 1 / H };
const field: Anchor = { kind: "field", x: 330 / W, y: 622 / H, width: 200 / W, height: 60 / H };

describe("aimantage", () => {
  it("pose la signature sur un trait proche", () => {
    const s = snap({ left: 90, top: 560, width: 120, height: 40 }, [line], W, H);
    expect(s?.anchor.kind).toBe("line");
    expect(s?.rect.top).toBeCloseTo(592.5 - 40 * 0.82, 3);
    expect(s?.rect.left).toBe(90);
  });

  it("ignore un trait trop loin", () => {
    expect(snap({ left: 90, top: 400, width: 120, height: 40 }, [line], W, H)).toBeNull();
  });

  it("ajuste l'élément dans un champ de signature", () => {
    const s = snap({ left: 380, top: 630, width: 300, height: 100 }, [field], W, H);
    expect(s?.anchor.kind).toBe("field");
    expect(s?.rect.width).toBeLessThanOrEqual(200);
    expect(s?.rect.height).toBeLessThanOrEqual(60);
    expect((s?.rect.width ?? 0) / (s?.rect.height ?? 1)).toBeCloseTo(3, 5);
  });

  it("propose d'abord le champ de signature", () => {
    const r = suggest([line, field], 120, 40, W, H);
    expect(r?.left).toBeGreaterThan(330);
  });
});
