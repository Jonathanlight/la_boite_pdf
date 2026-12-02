/**
 * Visionneuse : pages empilées et virtualisées, rendues à la demande dans
 * un canvas. Le rendu d'une page qui sort de l'écran est annulé.
 */
import { useVirtualizer } from "@tanstack/react-virtual";
import { useCallback, useEffect, useLayoutEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";

import { getDocument, renderPage } from "@/lib/render";
import type { PDFDocumentProxy } from "@/lib/pdf";

import { Icon, ICONS } from "./Icon";

const GAP = 24;
const ZOOMS = [0.5, 0.75, 1, 1.25, 1.5, 2, 3];

function PageCanvas({ doc, page, width }: { doc: PDFDocumentProxy; page: number; width: number }) {
  const canvas = useRef<HTMLCanvasElement>(null);
  useEffect(() => {
    let cancelled = false;
    let task: ReturnType<typeof renderPage> | null = null;
    void doc.getPage(page).then((p) => {
      if (cancelled || !canvas.current) return;
      task = renderPage(p, canvas.current, width);
      task.promise.catch(() => undefined);
    });
    return () => {
      cancelled = true;
      task?.cancel();
    };
  }, [doc, page, width]);
  return <canvas ref={canvas} className="block" />;
}

export interface OverlayArgs {
  doc: PDFDocumentProxy;
  page: number;
  /** Largeur affichée de la page, en pixels CSS. */
  width: number;
}

export function Viewer({
  path,
  onLoaded,
  renderOverlay,
  onPageChange,
  goTo,
  onScrollRatio,
  scrollTo,
}: {
  path: string;
  onLoaded?: (pageCount: number) => void;
  /** Calque interactif dessiné au-dessus de chaque page. */
  renderOverlay?: (args: OverlayArgs) => React.ReactNode;
  onPageChange?: (page: number) => void;
  /** Défile jusqu'à cette page quand la valeur change. */
  goTo?: { page: number; seq: number };
  /** Défilement relatif (0 à 1), pour synchroniser deux visionneuses. */
  onScrollRatio?: (ratio: number) => void;
  scrollTo?: { ratio: number; seq: number };
}) {
  const { t } = useTranslation();
  const [doc, setDoc] = useState<PDFDocumentProxy | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [aspect, setAspect] = useState(1.414);
  const [fitWidth, setFitWidth] = useState(800);
  const [zoom, setZoom] = useState<number | "fit">("fit");
  const [current, setCurrent] = useState(1);
  const scroller = useRef<HTMLDivElement>(null);

  useEffect(() => {
    let alive = true;
    setDoc(null);
    setError(null);
    getDocument(path)
      .then(async (d) => {
        const first = await d.getPage(1);
        const vp = first.getViewport({ scale: 1 });
        if (!alive) return;
        setAspect(vp.height / vp.width);
        setDoc(d);
        onLoaded?.(d.numPages);
      })
      .catch((e: unknown) => {
        if (alive) setError(e instanceof Error ? e.message : String(e));
      });
    return () => {
      alive = false;
    };
  }, [path, onLoaded]);

  useLayoutEffect(() => {
    const el = scroller.current;
    if (!el) return;
    const observer = new ResizeObserver(([entry]) => {
      setFitWidth(Math.max(240, Math.min(1100, (entry?.contentRect.width ?? 800) - 64)));
    });
    observer.observe(el);
    return () => {
      observer.disconnect();
    };
  }, []);

  const width = Math.round(zoom === "fit" ? fitWidth : 612 * zoom);
  const pageHeight = Math.round(width * aspect);

  const virtualizer = useVirtualizer({
    count: doc?.numPages ?? 0,
    getScrollElement: () => scroller.current,
    estimateSize: () => pageHeight + GAP,
    overscan: 2,
  });

  useEffect(() => {
    virtualizer.measure();
  }, [pageHeight, virtualizer]);

  const items = virtualizer.getVirtualItems();
  useEffect(() => {
    const el = scroller.current;
    if (!el || items.length === 0) return;
    const middle = el.scrollTop + el.clientHeight / 3;
    const hit = items.find((i) => i.start <= middle && i.end > middle) ?? items[0];
    if (hit) setCurrent(hit.index + 1);
  }, [items]);

  useEffect(() => {
    onPageChange?.(current);
  }, [current, onPageChange]);

  useEffect(() => {
    if (goTo && doc && goTo.page >= 1 && goTo.page <= doc.numPages) {
      virtualizer.scrollToIndex(goTo.page - 1, { align: "start" });
    }
  }, [goTo, doc, virtualizer]);

  // Défilement synchronisé : on ignore l'événement produit par scrollTo.
  const applied = useRef(-1);
  const ignoreNext = useRef(false);
  useEffect(() => {
    const el = scroller.current;
    if (!el || !scrollTo || scrollTo.seq === applied.current) return;
    applied.current = scrollTo.seq;
    const max = el.scrollHeight - el.clientHeight;
    const top = Math.round(scrollTo.ratio * max);
    if (Math.abs(el.scrollTop - top) > 1) {
      ignoreNext.current = true;
      el.scrollTop = top;
    }
  }, [scrollTo]);
  const onScroll = () => {
    const el = scroller.current;
    if (!el || !onScrollRatio) return;
    if (ignoreNext.current) {
      ignoreNext.current = false;
      return;
    }
    const max = el.scrollHeight - el.clientHeight;
    onScrollRatio(max > 0 ? el.scrollTop / max : 0);
  };

  const step = useCallback((dir: 1 | -1) => {
    setZoom((z) => {
      const now = z === "fit" ? fitWidth / 612 : z;
      const next = dir > 0 ? ZOOMS.find((v) => v > now + 0.01) : [...ZOOMS].reverse().find((v) => v < now - 0.01);
      return next ?? z;
    });
  }, [fitWidth]);

  const onKeyDown = (e: React.KeyboardEvent) => {
    if ((e.metaKey || e.ctrlKey) && (e.key === "=" || e.key === "+")) {
      e.preventDefault();
      step(1);
    } else if ((e.metaKey || e.ctrlKey) && e.key === "-") {
      e.preventDefault();
      step(-1);
    } else if ((e.metaKey || e.ctrlKey) && e.key === "0") {
      e.preventDefault();
      setZoom("fit");
    }
  };

  const percent = Math.round((width / 612) * 100);

  return (
    <div className="flex h-full min-h-0 flex-col" onKeyDown={onKeyDown}>
      <div className="flex h-11 shrink-0 items-center gap-1 border-b border-line bg-surface px-3 text-sm">
        <span className="px-2 text-muted tabular-nums" aria-live="polite">
          {doc ? t("viewer.page_of", { n: current, total: doc.numPages }) : t("viewer.loading")}
        </span>
        <div className="ml-auto flex items-center gap-1">
          <button type="button" aria-label={t("viewer.zoom_out")} onClick={() => { step(-1); }} className="flex size-8 items-center justify-center rounded-md hover:bg-sunken">
            <Icon d={ICONS.minus} size={16} />
          </button>
          <span className="w-12 text-center tabular-nums text-muted">{percent} %</span>
          <button type="button" aria-label={t("viewer.zoom_in")} onClick={() => { step(1); }} className="flex size-8 items-center justify-center rounded-md hover:bg-sunken">
            <Icon d={ICONS.plus} size={16} />
          </button>
          <button
            type="button"
            aria-label={t("viewer.fit_width")}
            aria-pressed={zoom === "fit"}
            onClick={() => { setZoom("fit"); }}
            className={`flex size-8 items-center justify-center rounded-md ${zoom === "fit" ? "bg-accent-soft text-accent-text" : "hover:bg-sunken"}`}
          >
            <Icon d={ICONS.fit} size={16} />
          </button>
        </div>
      </div>

      <div ref={scroller} tabIndex={0} onScroll={onScroll} className="min-h-0 flex-1 overflow-auto bg-canvas outline-none" data-selectable>
        {error ? (
          <div className="flex h-full flex-col items-center justify-center gap-2 p-8 text-center">
            <Icon d={ICONS.alert} size={28} className="text-danger" />
            <p className="max-w-md text-sm text-muted">{error}</p>
          </div>
        ) : !doc ? (
          <div className="flex justify-center pt-8">
            <div className="animate-pulse rounded-sm bg-surface" style={{ width, height: pageHeight }} />
          </div>
        ) : (
          <div className="relative mx-auto" style={{ height: virtualizer.getTotalSize() + GAP, width: width + 64 }}>
            {items.map((item) => (
              <div
                key={item.key}
                data-index={item.index}
                ref={virtualizer.measureElement}
                className="absolute left-8"
                style={{ transform: `translateY(${item.start + GAP}px)`, width }}
              >
                <div className="relative bg-white shadow-[0_4px_20px_rgb(0_0_0/0.18)]" style={{ minHeight: pageHeight }}>
                  <div role="img" aria-label={t("viewer.page_of", { n: item.index + 1, total: doc.numPages })}>
                    <PageCanvas doc={doc} page={item.index + 1} width={width} />
                  </div>
                  {renderOverlay?.({ doc, page: item.index + 1, width })}
                </div>
              </div>
            ))}
          </div>
        )}
      </div>
    </div>
  );
}
