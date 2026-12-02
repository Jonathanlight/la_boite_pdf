/**
 * Calque d'édition au-dessus d'une page : éléments posés, déplacement,
 * redimensionnement (proportions gardées), rotation, aimantage et dépôt
 * depuis la bibliothèque.
 */
import { useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";

import type { Anchor } from "@/lib/bridge";
import type { PDFDocumentProxy } from "@/lib/pdf";
import { snap, type Rect } from "@/lib/signature/snap";
import { svgDataUrl } from "@/lib/signature/svg";
import { useSigning, type PlacedElement } from "@/stores/signing";

export const DRAG_MIME = "text/x-lbp-item";

/** Taille affichée de chaque page, en points (rotation comprise). */
const sizes = new WeakMap<PDFDocumentProxy, Map<number, Promise<{ w: number; h: number }>>>();

export function pageSize(doc: PDFDocumentProxy, page: number): Promise<{ w: number; h: number }> {
  let perDoc = sizes.get(doc);
  if (!perDoc) {
    perDoc = new Map();
    sizes.set(doc, perDoc);
  }
  let p = perDoc.get(page);
  if (!p) {
    p = doc.getPage(page).then((pg) => {
      const vp = pg.getViewport({ scale: 1 });
      return { w: vp.width, h: vp.height };
    });
    perDoc.set(page, p);
  }
  return p;
}

export function appliesTo(e: PlacedElement, page: number): boolean {
  return e.allPages ? !e.exclude.includes(page) : e.page === page;
}

type Gesture =
  | { kind: "move"; id: string; startX: number; startY: number; el: PlacedElement; moved: boolean }
  | { kind: "resize"; id: string; startX: number; startY: number; el: PlacedElement; sx: number; sy: number; moved: boolean }
  | { kind: "rotate"; id: string; cx: number; cy: number; el: PlacedElement; moved: boolean };

function ElementView({ el, scale, pageW, pageH, selected, snapped }: {
  el: PlacedElement;
  scale: number;
  pageW: number;
  pageH: number;
  selected: boolean;
  snapped: boolean;
}) {
  const { t } = useTranslation();
  const style: React.CSSProperties = {
    left: el.x * pageW * scale,
    top: el.y * pageH * scale,
    width: el.width * scale,
    height: el.height * scale,
    transform: el.rotation ? `rotate(${el.rotation}deg)` : undefined,
  };
  const label = t(`sign.role_${el.role}`);
  return (
    <div
      data-element={el.id}
      role="button"
      tabIndex={0}
      aria-label={label}
      aria-pressed={selected}
      className={`absolute cursor-move touch-none rounded-[2px] outline-offset-0 ${
        selected ? "outline-[1.5px] outline-accent outline" : "hover:outline hover:outline-1 hover:outline-accent/50"
      }`}
      style={style}
    >
      {el.content.type === "svg" ? (
        <img src={svgDataUrl(el.content.svg, el.content.color)} alt="" draggable={false} className="pointer-events-none h-full w-full" />
      ) : (
        <span
          className="pointer-events-none block whitespace-nowrap"
          style={{
            color: el.content.color,
            fontFamily: "Helvetica, Arial, sans-serif",
            fontSize: el.height * 0.72 * scale,
            lineHeight: `${el.height * scale}px`,
          }}
        >
          {el.content.text}
        </span>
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
          <span
            data-handle="rotate"
            className="absolute -top-8 left-[calc(50%-6px)] size-3 cursor-grab rounded-full border-[1.5px] border-accent bg-white"
          />
          {snapped && (
            <span className="pointer-events-none absolute -bottom-6 left-0 rounded bg-[#C77A16] px-1.5 py-0.5 text-[11px] font-semibold whitespace-nowrap text-white">
              {t("sign.snapped")}
            </span>
          )}
        </>
      )}
    </div>
  );
}

export function SignOverlay({
  doc,
  page,
  width,
  anchors,
  onDropItem,
}: {
  doc: PDFDocumentProxy;
  page: number;
  width: number;
  anchors: Anchor[];
  onDropItem: (itemId: string, page: number, xPt: number, yPt: number) => void;
}) {
  const { elements, selected, select, begin, live } = useSigning();
  const [size, setSize] = useState<{ w: number; h: number } | null>(null);
  const [snappedId, setSnappedId] = useState<string | null>(null);
  const [showAnchors, setShowAnchors] = useState(false);
  const gesture = useRef<Gesture | null>(null);
  const layer = useRef<HTMLDivElement>(null);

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
  const mine = elements.filter((e) => appliesTo(e, page));

  const toPt = (e: React.PointerEvent | React.DragEvent) => {
    const r = layer.current?.getBoundingClientRect();
    return { x: (e.clientX - (r?.left ?? 0)) / scale, y: (e.clientY - (r?.top ?? 0)) / scale };
  };

  const update = (id: string, patch: Partial<PlacedElement>) => {
    const g = gesture.current;
    if (g && !g.moved) {
      begin();
      g.moved = true;
    }
    live(useSigning.getState().elements.map((e) => (e.id === id ? { ...e, ...patch } : e)));
  };

  const onPointerDown = (e: React.PointerEvent) => {
    const target = e.target as HTMLElement;
    const host = target.closest<HTMLElement>("[data-element]");
    if (!host) {
      select(null);
      return;
    }
    const id = host.dataset.element ?? "";
    const el = elements.find((x) => x.id === id);
    if (!el) return;
    select(id);
    e.currentTarget.setPointerCapture(e.pointerId);
    const p = toPt(e);
    const handle = target.dataset.handle;
    if (handle === "rotate") {
      gesture.current = {
        kind: "rotate",
        id,
        el,
        moved: false,
        cx: el.x * size.w + el.width / 2,
        cy: el.y * size.h + el.height / 2,
      };
    } else if (handle?.startsWith("resize:")) {
      const [, sx, sy] = handle.split(":");
      gesture.current = { kind: "resize", id, el, moved: false, startX: p.x, startY: p.y, sx: Number(sx), sy: Number(sy) };
    } else {
      gesture.current = { kind: "move", id, el, moved: false, startX: p.x, startY: p.y };
    }
    setShowAnchors(anchors.length > 0);
  };

  const onPointerMove = (e: React.PointerEvent) => {
    const g = gesture.current;
    if (!g) return;
    const p = toPt(e);
    if (g.kind === "move") {
      const rect: Rect = {
        left: g.el.x * size.w + (p.x - g.startX),
        top: g.el.y * size.h + (p.y - g.startY),
        width: g.el.width,
        height: g.el.height,
      };
      const s = e.altKey ? null : snap(rect, anchors, size.w, size.h);
      const r = s?.rect ?? rect;
      setSnappedId(s ? g.id : null);
      update(g.id, { x: r.left / size.w, y: r.top / size.h, width: r.width, height: r.height });
    } else if (g.kind === "resize") {
      const aspect = g.el.width / g.el.height;
      const dx = (p.x - g.startX) * g.sx;
      const dy = (p.y - g.startY) * g.sy;
      const w = Math.max(12, Math.abs(dx) > Math.abs(dy * aspect) ? g.el.width + dx : (g.el.height + dy) * aspect);
      const h = w / aspect;
      const left = g.sx < 0 ? g.el.x * size.w + (g.el.width - w) : g.el.x * size.w;
      const top = g.sy < 0 ? g.el.y * size.h + (g.el.height - h) : g.el.y * size.h;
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
    gesture.current = null;
    setShowAnchors(false);
    window.setTimeout(() => {
      setSnappedId(null);
    }, 900);
  };

  return (
    <div
      ref={layer}
      className="absolute inset-0"
      onPointerDown={onPointerDown}
      onPointerMove={onPointerMove}
      onPointerUp={onPointerUp}
      onPointerCancel={onPointerUp}
      onDragOver={(e) => {
        if (e.dataTransfer.types.includes(DRAG_MIME)) {
          e.preventDefault();
          e.dataTransfer.dropEffect = "copy";
        }
      }}
      onDrop={(e) => {
        const id = e.dataTransfer.getData(DRAG_MIME);
        if (!id) return;
        e.preventDefault();
        const p = toPt(e);
        onDropItem(id, page, p.x, p.y);
      }}
    >
      {showAnchors &&
        anchors.map((a, i) => (
          <div
            key={i}
            aria-hidden="true"
            className={`pointer-events-none absolute ${a.kind === "line" ? "border-b-2 border-[#F2A43A]" : "rounded-sm border border-dashed border-[#F2A43A]/80 bg-[#F2A43A]/10"}`}
            style={{
              left: a.x * size.w * scale,
              top: a.y * size.h * scale,
              width: a.width * size.w * scale,
              height: Math.max(2, a.height * size.h * scale),
            }}
          />
        ))}
      {mine.map((el) => (
        <ElementView
          key={el.id}
          el={el}
          scale={scale}
          pageW={size.w}
          pageH={size.h}
          selected={selected === el.id}
          snapped={snappedId === el.id}
        />
      ))}
    </div>
  );
}
