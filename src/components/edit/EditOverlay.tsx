/**
 * Calque de l'éditeur au-dessus d'une page : création des calques (cadre
 * tracé, clic pour le texte, main levée), sélection, déplacement,
 * redimensionnement et rotation.
 */
import { useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";

import { pageSize } from "@/components/signature/SignOverlay";
import { bridge } from "@/lib/bridge";
import type { PDFDocumentProxy } from "@/lib/pdf";
import { CSS_FONTS, layerSvg, newLayer, useEditing, type Layer, type LayerKind } from "@/stores/editing";

export type EditTool = "select" | Exclude<LayerKind, "image">;

/** Aperçus des images choisies (URL blob), par chemin. */
const previews = new Map<string, Promise<string>>();

export function imagePreview(path: string): Promise<string> {
  let p = previews.get(path);
  if (!p) {
    p = bridge.imagePreview(path).then((bytes) => URL.createObjectURL(new Blob([bytes], { type: "image/png" })));
    previews.set(path, p);
  }
  return p;
}

function ImageView({ path }: { path: string }) {
  const [src, setSrc] = useState<string | null>(null);
  useEffect(() => {
    let alive = true;
    void imagePreview(path).then(
      (u) => {
        if (alive) setSrc(u);
      },
      () => undefined,
    );
    return () => {
      alive = false;
    };
  }, [path]);
  return src ? <img src={src} alt="" draggable={false} className="pointer-events-none h-full w-full" /> : <div className="h-full w-full animate-pulse bg-sunken" />;
}

function LayerView({ layer, scale, pageW, pageH, selected }: { layer: Layer; scale: number; pageW: number; pageH: number; selected: boolean }) {
  const { t } = useTranslation();
  const style: React.CSSProperties = {
    left: layer.x * pageW * scale,
    top: layer.y * pageH * scale,
    width: layer.width * scale,
    height: layer.height * scale,
    transform: layer.rotation ? `rotate(${layer.rotation}deg)` : undefined,
    opacity: layer.opacity,
    mixBlendMode: layer.kind === "highlight" ? "multiply" : undefined,
  };
  return (
    <div
      data-layer={layer.id}
      role="button"
      tabIndex={0}
      aria-label={t(`edit.kind_${layer.kind}`)}
      aria-pressed={selected}
      className={`absolute cursor-move touch-none ${selected ? "outline outline-[1.5px] outline-accent" : "hover:outline hover:outline-1 hover:outline-accent/50"}`}
      style={style}
    >
      {layer.kind === "text" ? (
        <div
          className="pointer-events-none h-full w-full overflow-hidden"
          style={{
            color: layer.color,
            fontFamily: CSS_FONTS[layer.family],
            fontWeight: layer.bold ? 700 : 400,
            fontStyle: layer.italic ? "italic" : "normal",
            fontSize: layer.size * scale,
            lineHeight: 1.2,
            textAlign: layer.align,
            whiteSpace: "pre-wrap",
            overflowWrap: "break-word",
          }}
        >
          {layer.text || <span className="opacity-40">{t("edit.type_here")}</span>}
        </div>
      ) : layer.kind === "image" ? (
        <ImageView path={layer.path} />
      ) : (
        <img src={`data:image/svg+xml;charset=utf-8,${encodeURIComponent(layerSvg(layer))}`} alt="" draggable={false} className="pointer-events-none h-full w-full" />
      )}
      {selected && (
        <>
          {(
            [
              [-1, -1],
              [1, -1],
              [-1, 1],
              [1, 1],
            ] as const
          ).map(([sx, sy]) => (
            <span
              key={`${sx}${sy}`}
              data-handle={`resize:${sx}:${sy}`}
              className="absolute size-[11px] rounded-[2px] border-[1.5px] border-accent bg-white"
              style={{
                left: sx < 0 ? -6 : undefined,
                right: sx > 0 ? -6 : undefined,
                top: sy < 0 ? -6 : undefined,
                bottom: sy > 0 ? -6 : undefined,
                cursor: sx === sy ? "nwse-resize" : "nesw-resize",
              }}
            />
          ))}
          <span className="pointer-events-none absolute -top-6 left-1/2 h-5 w-[1.5px] bg-accent" />
          <span data-handle="rotate" className="absolute -top-8 left-[calc(50%-6px)] size-3 cursor-grab rounded-full border-[1.5px] border-accent bg-white" />
        </>
      )}
    </div>
  );
}

type Gesture =
  | { kind: "move"; id: string; startX: number; startY: number; layer: Layer; moved: boolean }
  | { kind: "resize"; id: string; startX: number; startY: number; layer: Layer; sx: number; sy: number; moved: boolean }
  | { kind: "rotate"; id: string; cx: number; cy: number; layer: Layer; moved: boolean }
  | { kind: "create"; tool: Exclude<EditTool, "select" | "draw">; startX: number; startY: number; x: number; y: number }
  | { kind: "draw"; points: [number, number][] };

export function EditOverlay({
  doc,
  page,
  width,
  tool,
  defaults,
  onCreated,
}: {
  doc: PDFDocumentProxy;
  page: number;
  width: number;
  tool: EditTool;
  /** Réglages courants (couleur, épaisseur…) appliqués aux nouveaux calques. */
  defaults: Partial<Layer>;
  onCreated: (layer: Layer) => void;
}) {
  const { layers, selected, select, begin, live, add } = useEditing();
  const [size, setSize] = useState<{ w: number; h: number } | null>(null);
  const [draft, setDraft] = useState<Gesture | null>(null);
  const gesture = useRef<Gesture | null>(null);
  const area = useRef<HTMLDivElement>(null);

  useEffect(() => {
    let alive = true;
    void pageSize(doc, page).then((s) => {
      if (alive) setSize(s);
    });
    return () => {
      alive = false;
    };
  }, [doc, page]);

  if (!size) return null;
  const scale = width / size.w;
  const mine = layers.filter((l) => l.page === page);

  const toPt = (e: React.PointerEvent) => {
    const r = area.current?.getBoundingClientRect();
    return {
      x: Math.max(0, Math.min(size.w, (e.clientX - (r?.left ?? 0)) / scale)),
      y: Math.max(0, Math.min(size.h, (e.clientY - (r?.top ?? 0)) / scale)),
    };
  };

  const update = (id: string, patch: Partial<Layer>) => {
    const g = gesture.current;
    if (g && "moved" in g && !g.moved) {
      begin();
      g.moved = true;
    }
    live(useEditing.getState().layers.map((l) => (l.id === id ? { ...l, ...patch } : l)));
  };

  const create = (kind: LayerKind, left: number, top: number, w: number, h: number, extra: Partial<Layer> = {}) => {
    const layer = { ...newLayer(kind, page, left / size.w, top / size.h, w, h), ...defaults, ...extra };
    add(layer);
    onCreated(layer);
  };

  const onPointerDown = (e: React.PointerEvent) => {
    const target = e.target as HTMLElement;
    const p = toPt(e);
    e.currentTarget.setPointerCapture(e.pointerId);
    if (tool === "draw") {
      gesture.current = { kind: "draw", points: [[p.x, p.y]] };
      setDraft(gesture.current);
      return;
    }
    if (tool !== "select") {
      if (tool === "text") {
        const lines = 2;
        const h = (defaults.size ?? 14) * 1.2 * lines + 4;
        create("text", Math.min(p.x, size.w - 40), Math.min(p.y, size.h - h), Math.min(220, size.w - p.x), h);
        gesture.current = null;
        return;
      }
      gesture.current = { kind: "create", tool, startX: p.x, startY: p.y, x: p.x, y: p.y };
      setDraft(gesture.current);
      return;
    }
    const host = target.closest<HTMLElement>("[data-layer]");
    if (!host) {
      select(null);
      return;
    }
    const id = host.dataset.layer ?? "";
    const layer = layers.find((l) => l.id === id);
    if (!layer) return;
    select(id);
    const handle = target.dataset.handle;
    if (handle === "rotate") {
      gesture.current = { kind: "rotate", id, layer, moved: false, cx: layer.x * size.w + layer.width / 2, cy: layer.y * size.h + layer.height / 2 };
    } else if (handle?.startsWith("resize:")) {
      const [, sx, sy] = handle.split(":");
      gesture.current = { kind: "resize", id, layer, moved: false, startX: p.x, startY: p.y, sx: Number(sx), sy: Number(sy) };
    } else {
      gesture.current = { kind: "move", id, layer, moved: false, startX: p.x, startY: p.y };
    }
  };

  const onPointerMove = (e: React.PointerEvent) => {
    const g = gesture.current;
    if (!g) return;
    const p = toPt(e);
    if (g.kind === "draw") {
      const last = g.points[g.points.length - 1];
      if (last && Math.hypot(p.x - last[0], p.y - last[1]) < 1.2) return;
      g.points = [...g.points, [p.x, p.y]];
      setDraft({ ...g });
    } else if (g.kind === "create") {
      g.x = p.x;
      g.y = p.y;
      setDraft({ ...g });
    } else if (g.kind === "move") {
      const l = g.layer;
      const left = Math.max(-l.width / 2, Math.min(size.w - l.width / 2, l.x * size.w + (p.x - g.startX)));
      const top = Math.max(-l.height / 2, Math.min(size.h - l.height / 2, l.y * size.h + (p.y - g.startY)));
      update(g.id, { x: left / size.w, y: top / size.h });
    } else if (g.kind === "resize") {
      const l = g.layer;
      let w = Math.max(6, l.width + (p.x - g.startX) * g.sx);
      let h = Math.max(6, l.height + (p.y - g.startY) * g.sy);
      // Images et Maj : proportions gardées.
      if (l.kind === "image" || e.shiftKey) {
        const aspect = l.width / l.height;
        if (w / h > aspect) h = w / aspect;
        else w = h * aspect;
      }
      const left = g.sx < 0 ? l.x * size.w + (l.width - w) : l.x * size.w;
      const top = g.sy < 0 ? l.y * size.h + (l.height - h) : l.y * size.h;
      update(g.id, { width: w, height: h, x: left / size.w, y: top / size.h });
    } else {
      let deg = (Math.atan2(p.y - g.cy, p.x - g.cx) * 180) / Math.PI + 90;
      deg = ((deg % 360) + 360) % 360;
      const step = e.shiftKey ? 15 : 90;
      const near = Math.round(deg / step) * step;
      if (e.shiftKey || Math.abs(deg - near) < 4) deg = near % 360;
      update(g.id, { rotation: Math.round(deg * 10) / 10 });
    }
  };

  const onPointerUp = () => {
    const g = gesture.current;
    gesture.current = null;
    setDraft(null);
    if (!g) return;
    if (g.kind === "draw") {
      if (g.points.length < 2) return;
      const sw = defaults.strokeWidth ?? 2;
      const xs = g.points.map((q) => q[0]);
      const ys = g.points.map((q) => q[1]);
      const left = Math.min(...xs) - sw;
      const top = Math.min(...ys) - sw;
      const w = Math.max(...xs) - left + sw;
      const h = Math.max(...ys) - top + sw;
      const points = g.points.map(([x, y]) => [(x - left) / w, (y - top) / h] as [number, number]);
      create("draw", left, top, w, h, { points });
    } else if (g.kind === "create") {
      let w = Math.abs(g.x - g.startX);
      let h = Math.abs(g.y - g.startY);
      const line = g.tool === "line" || g.tool === "arrow";
      if (w < 4 && h < 4) {
        // Simple clic : taille par défaut.
        w = g.tool === "highlight" ? 160 : 100;
        h = g.tool === "highlight" ? 16 : line ? 4 : 60;
      }
      const flip = line && g.x - g.startX > 0 !== g.y - g.startY > 0;
      create(g.tool, Math.min(g.startX, g.x), Math.min(g.startY, g.y), Math.max(w, 4), Math.max(h, 4), line ? { flip } : {});
    }
  };

  const draftBox =
    draft?.kind === "create"
      ? { left: Math.min(draft.startX, draft.x) * scale, top: Math.min(draft.startY, draft.y) * scale, width: Math.abs(draft.x - draft.startX) * scale, height: Math.abs(draft.y - draft.startY) * scale }
      : null;

  return (
    <div
      ref={area}
      className={`absolute inset-0 ${tool === "select" ? "" : "cursor-crosshair"}`}
      onPointerDown={onPointerDown}
      onPointerMove={onPointerMove}
      onPointerUp={onPointerUp}
      onPointerCancel={onPointerUp}
    >
      {mine.map((l) => (
        <LayerView key={l.id} layer={l} scale={scale} pageW={size.w} pageH={size.h} selected={selected === l.id} />
      ))}
      {draftBox && (
        <div
          aria-hidden="true"
          className={`pointer-events-none absolute border border-dashed border-accent ${draft?.kind === "create" && draft.tool === "highlight" ? "bg-[#FFE600]/50" : "bg-accent/5"}`}
          style={draftBox}
        />
      )}
      {draft?.kind === "draw" && (
        <svg aria-hidden="true" className="pointer-events-none absolute inset-0 h-full w-full">
          <polyline
            points={draft.points.map(([x, y]) => `${x * scale},${y * scale}`).join(" ")}
            fill="none"
            stroke={defaults.color ?? "#C0392B"}
            strokeWidth={(defaults.strokeWidth ?? 2) * scale}
            strokeLinecap="round"
            strokeLinejoin="round"
          />
        </svg>
      )}
    </div>
  );
}
