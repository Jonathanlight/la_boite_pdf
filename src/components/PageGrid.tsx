/**
 * Grille de miniatures virtualisée : seules les lignes visibles sont montées,
 * ce qui permet d'afficher un PDF de 1 000 pages sans geler l'interface.
 */
import { useVirtualizer } from "@tanstack/react-virtual";
import { useLayoutEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";

import { PageThumb } from "./PageThumb";

export function PageGrid({
  path,
  pageCount,
  thumbWidth = 132,
  selected,
  onSelect,
}: {
  path: string;
  pageCount: number;
  thumbWidth?: number;
  selected?: number;
  onSelect?: (page: number) => void;
}) {
  const { t } = useTranslation();
  const scroller = useRef<HTMLDivElement>(null);
  const [columns, setColumns] = useState(4);
  const gap = 20;
  const rowHeight = Math.round(thumbWidth * 1.414) + 30 + gap;

  useLayoutEffect(() => {
    const el = scroller.current;
    if (!el) return;
    const observer = new ResizeObserver(([entry]) => {
      const width = entry?.contentRect.width ?? 0;
      setColumns(Math.max(1, Math.floor((width + gap) / (thumbWidth + 16 + gap))));
    });
    observer.observe(el);
    return () => {
      observer.disconnect();
    };
  }, [thumbWidth]);

  const rows = Math.ceil(pageCount / columns);
  const virtualizer = useVirtualizer({
    count: rows,
    getScrollElement: () => scroller.current,
    estimateSize: () => rowHeight,
    overscan: 2,
  });

  return (
    <div ref={scroller} className="h-full overflow-y-auto px-6 py-5">
      <div role="list" aria-label={t("viewer.pages")} className="relative w-full" style={{ height: virtualizer.getTotalSize() }}>
        {virtualizer.getVirtualItems().map((row) => (
          <div
            key={row.key}
            className="absolute inset-x-0 flex justify-start"
            style={{ transform: `translateY(${row.start}px)`, gap }}
          >
            {Array.from({ length: columns }, (_, c) => {
              const page = row.index * columns + c + 1;
              if (page > pageCount) return null;
              const isSelected = page === selected;
              return (
                <button
                  key={page}
                  type="button"
                  role="listitem"
                  aria-current={isSelected ? "true" : undefined}
                  aria-label={t("viewer.page_of", { n: page, total: pageCount })}
                  onClick={() => onSelect?.(page)}
                  className={`flex flex-col items-center gap-1.5 rounded-lg p-2 transition-colors ${
                    isSelected ? "bg-accent-soft" : "hover:bg-sunken"
                  }`}
                >
                  <PageThumb path={path} page={page} width={thumbWidth} />
                  <span className="text-[11px] text-subtle">{page}</span>
                </button>
              );
            })}
          </div>
        ))}
      </div>
    </div>
  );
}
