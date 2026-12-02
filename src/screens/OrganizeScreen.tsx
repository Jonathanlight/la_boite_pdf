/**
 * Organiser : grille de pages éditable. Réordonner (glisser-déposer),
 * supprimer, faire pivoter, dupliquer, insérer une page blanche ou les
 * pages d'un autre PDF, annuler / rétablir, puis enregistrer une copie.
 */
import { useVirtualizer } from "@tanstack/react-virtual";
import { useCallback, useEffect, useLayoutEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";

import { Icon, ICONS } from "@/components/Icon";
import { JobQueue } from "@/components/JobQueue";
import { PageThumb } from "@/components/PageThumb";
import { bridge, isErrorPayload } from "@/lib/bridge";
import { useJobs } from "@/stores/jobs";
import { usePasswords } from "@/stores/passwords";
import { baseName, useUi } from "@/stores/ui";

type Item =
  | { key: string; kind: "page"; src: number; page: number; rotate: number }
  | { key: string; kind: "blank"; width: number; height: number; rotate: number };

const THUMB = 120;
const CELL = THUMB + 36;

let counter = 0;
const key = () => `k${++counter}`;

export function OrganizeScreen({ path }: { path: string }) {
  const { t } = useTranslation();
  const go = useUi((s) => s.go);
  const addJob = useJobs((s) => s.add);
  const [sources, setSources] = useState<string[]>([path]);
  const [items, setItems] = useState<Item[]>([]);
  const [past, setPast] = useState<Item[][]>([]);
  const [future, setFuture] = useState<Item[][]>([]);
  const [selected, setSelected] = useState<Set<string>>(new Set());
  const [anchor, setAnchor] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [columns, setColumns] = useState(5);
  const scroller = useRef<HTMLDivElement>(null);
  const dragKeys = useRef<string[] | null>(null);

  const input = useCallback((p: string) => {
    const password = usePasswords.getState().get(p);
    return password !== undefined ? { path: p, password } : { path: p };
  }, []);

  useEffect(() => {
    void bridge.inspectPdf(input(path)).then(
      (info) => {
        setItems(Array.from({ length: info.page_count }, (_, i) => ({ key: key(), kind: "page", src: 0, page: i + 1, rotate: 0 })));
      },
      (e: unknown) => {
        setError(isErrorPayload(e) ? t(`errors.${e.code}`, { defaultValue: e.message }) : String(e));
      },
    );
  }, [path, input, t]);

  const commit = (next: Item[]) => {
    setPast((p) => [...p.slice(-99), items]);
    setFuture([]);
    setItems(next);
  };
  const undo = () => {
    const prev = past[past.length - 1];
    if (!prev) return;
    setPast(past.slice(0, -1));
    setFuture([items, ...future]);
    setItems(prev);
  };
  const redo = () => {
    const [next, ...rest] = future;
    if (!next) return;
    setFuture(rest);
    setPast([...past, items]);
    setItems(next);
  };

  const sel = items.filter((i) => selected.has(i.key));
  const lastSelectedIndex = Math.max(-1, ...items.map((it, i) => (selected.has(it.key) ? i : -1)));

  const rotate = (delta: number) => {
    commit(items.map((it) => (selected.has(it.key) ? { ...it, rotate: (((it.rotate + delta) % 360) + 360) % 360 } : it)));
  };
  const remove = () => {
    const next = items.filter((it) => !selected.has(it.key));
    if (next.length === 0) {
      setError(t("organize.keep_one"));
      return;
    }
    commit(next);
    setSelected(new Set());
  };
  const duplicate = () => {
    const next: Item[] = [];
    for (const it of items) {
      next.push(it);
      if (selected.has(it.key)) next.push({ ...it, key: key() });
    }
    commit(next);
  };
  const insertAt = (extra: Item[]) => {
    const at = lastSelectedIndex >= 0 ? lastSelectedIndex + 1 : items.length;
    commit([...items.slice(0, at), ...extra, ...items.slice(at)]);
    setSelected(new Set(extra.map((e) => e.key)));
  };
  const insertBlank = () => {
    insertAt([{ key: key(), kind: "blank", width: 595.28, height: 841.89, rotate: 0 }]);
  };
  const insertPdf = async () => {
    const [file] = await bridge.pickFiles(["pdf"], false);
    if (!file) return;
    try {
      const info = await bridge.inspectPdf(input(file));
      const src = sources.length;
      setSources([...sources, file]);
      insertAt(Array.from({ length: info.page_count }, (_, i) => ({ key: key(), kind: "page", src, page: i + 1, rotate: 0 })));
    } catch (e) {
      setError(isErrorPayload(e) ? t(`errors.${e.code}`, { defaultValue: e.message }) : String(e));
    }
  };

  const click = (e: React.MouseEvent, k: string) => {
    if (e.shiftKey && anchor) {
      const a = items.findIndex((i) => i.key === anchor);
      const b = items.findIndex((i) => i.key === k);
      const [lo, hi] = a < b ? [a, b] : [b, a];
      setSelected(new Set(items.slice(lo, hi + 1).map((i) => i.key)));
    } else if (e.metaKey || e.ctrlKey) {
      const next = new Set(selected);
      if (next.has(k)) next.delete(k);
      else next.add(k);
      setSelected(next);
      setAnchor(k);
    } else {
      setSelected(new Set([k]));
      setAnchor(k);
    }
  };

  /** Dépose les pages glissées juste avant `target`. */
  const drop = (target: string) => {
    const moving = dragKeys.current;
    dragKeys.current = null;
    if (!moving || moving.includes(target)) return;
    const moved = items.filter((i) => moving.includes(i.key));
    const rest = items.filter((i) => !moving.includes(i.key));
    const at = rest.findIndex((i) => i.key === target);
    commit([...rest.slice(0, at), ...moved, ...rest.slice(at)]);
  };

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      const tag = (e.target as HTMLElement | null)?.tagName;
      if (tag === "INPUT" || tag === "SELECT") return;
      const mod = e.metaKey || e.ctrlKey;
      if (mod && e.key.toLowerCase() === "z") {
        e.preventDefault();
        if (e.shiftKey) redo();
        else undo();
      } else if (mod && e.key.toLowerCase() === "a") {
        e.preventDefault();
        setSelected(new Set(items.map((i) => i.key)));
      } else if ((e.key === "Delete" || e.key === "Backspace") && selected.size > 0) {
        e.preventDefault();
        remove();
      } else if (e.key === "Escape") {
        setSelected(new Set());
      }
    };
    window.addEventListener("keydown", onKey);
    return () => {
      window.removeEventListener("keydown", onKey);
    };
  });

  useLayoutEffect(() => {
    const el = scroller.current;
    if (!el) return;
    const obs = new ResizeObserver(([entry]) => {
      setColumns(Math.max(1, Math.floor(((entry?.contentRect.width ?? 800) - 32) / (CELL + 16))));
    });
    obs.observe(el);
    return () => {
      obs.disconnect();
    };
  }, []);

  const rows = Math.ceil(items.length / columns);
  const virtualizer = useVirtualizer({
    count: rows,
    getScrollElement: () => scroller.current,
    estimateSize: () => Math.round(THUMB * 1.414) + 56,
    overscan: 2,
  });

  const save = async () => {
    setError(null);
    try {
      const pages = items.map((it) =>
        it.kind === "page" ? { kind: "page", src: it.src, page: it.page, rotate: it.rotate } : { kind: "blank", width: it.rotate % 180 ? it.height : it.width, height: it.rotate % 180 ? it.width : it.height },
      );
      const inputs = sources.map(input);
      const id = await bridge.submitJob("organize", inputs, { pages }, { suffix: "_organise" });
      addJob(id, "organize", [path], false);
    } catch (e) {
      setError(isErrorPayload(e) ? t(`errors.${e.code}`, { defaultValue: e.message }) : String(e));
    }
  };

  const toolbar: [string, string, () => void, boolean][] = [
    [t("organize.rotate_left"), "M9 4H4v5M4 9a8 8 0 1 1 3 6.2", () => { rotate(-90); }, sel.length === 0],
    [t("organize.rotate_right"), "M15 4h5v5M20 9a8 8 0 1 0-3 6.2", () => { rotate(90); }, sel.length === 0],
    [t("organize.duplicate"), "M8 8h12v12H8zM4 16V4h12", duplicate, sel.length === 0],
    [t("organize.delete"), "M4 7h16M10 11v6M14 11v6M6 7l1 13h10l1-13M9 7V4h6v3", remove, sel.length === 0],
    [t("organize.insert_blank"), "M6 3h9l4 4v14H6zM12 11v6M9 14h6", insertBlank, false],
    [t("organize.insert_pdf"), "M6 3h9l4 4v14H6zM9 14l3-3 3 3M12 11v7", () => void insertPdf(), false],
  ];

  return (
    <div className="flex min-w-0 flex-1 flex-col">
      <header className="flex h-14 shrink-0 items-center gap-3 border-b border-line bg-surface px-4">
        <button type="button" aria-label={t("nav.back")} onClick={() => { go({ name: "home" }); }} className="flex size-9 items-center justify-center rounded-lg hover:bg-sunken">
          <Icon d={ICONS.back} />
        </button>
        <div className="flex min-w-0 flex-col">
          <h1 className="truncate text-sm font-semibold" title={path}>{baseName(path)}</h1>
          <p className="text-xs text-subtle">{t("tools.organize.name")} · {t("files.pages", { count: items.length })}{sel.length > 0 && ` · ${t("organize.selected", { count: sel.length })}`}</p>
        </div>
        <div role="toolbar" aria-label={t("organize.toolbar")} className="ml-4 flex items-center gap-1 border-l border-line pl-3">
          <button type="button" aria-label={t("sign.undo")} title={t("sign.undo")} disabled={past.length === 0} onClick={undo} className="flex size-9 items-center justify-center rounded-lg hover:bg-sunken disabled:opacity-35"><Icon d="M9 14L4 9l5-5M4 9h11a5 5 0 0 1 0 10h-3" /></button>
          <button type="button" aria-label={t("sign.redo")} title={t("sign.redo")} disabled={future.length === 0} onClick={redo} className="flex size-9 items-center justify-center rounded-lg hover:bg-sunken disabled:opacity-35"><Icon d="M15 14l5-5-5-5M20 9H9a5 5 0 0 0 0 10h3" /></button>
          <span className="mx-1 h-6 w-px bg-line" />
          {toolbar.map(([label, icon, fn, disabled]) => (
            <button key={label} type="button" aria-label={label} title={label} disabled={disabled} onClick={fn} className="flex size-9 items-center justify-center rounded-lg hover:bg-sunken disabled:opacity-35">
              <Icon d={icon} />
            </button>
          ))}
        </div>
        <button type="button" disabled={items.length === 0} onClick={() => void save()} className="ml-auto h-9 rounded-[10px] bg-accent px-4 text-[13px] font-semibold text-on-accent hover:bg-accent-hover disabled:opacity-40">
          {t("organize.save")}
        </button>
      </header>

      <div className="flex min-h-0 flex-1">
        <div ref={scroller} className="min-w-0 flex-1 overflow-y-auto bg-canvas px-4 py-5" onClick={(e) => { if (e.target === e.currentTarget) setSelected(new Set()); }}>
          <div role="listbox" aria-multiselectable="true" aria-label={t("viewer.pages")} className="relative w-full" style={{ height: virtualizer.getTotalSize() }}>
            {virtualizer.getVirtualItems().map((row) => (
              <div key={row.key} className="absolute inset-x-0 flex gap-4" style={{ transform: `translateY(${row.start}px)` }}>
                {items.slice(row.index * columns, row.index * columns + columns).map((it, j) => {
                  const index = row.index * columns + j;
                  const isSel = selected.has(it.key);
                  return (
                    <div
                      key={it.key}
                      role="option"
                      aria-selected={isSel}
                      tabIndex={0}
                      draggable
                      onDragStart={() => { dragKeys.current = isSel ? sel.map((s) => s.key) : [it.key]; }}
                      onDragOver={(e) => { e.preventDefault(); }}
                      onDrop={() => { drop(it.key); }}
                      onClick={(e) => { click(e, it.key); }}
                      onKeyDown={(e) => { if (e.key === " " || e.key === "Enter") { e.preventDefault(); setSelected(new Set([it.key])); } }}
                      className={`flex cursor-grab flex-col items-center gap-1.5 rounded-xl p-2 transition-colors ${isSel ? "bg-accent-soft ring-2 ring-accent" : "hover:bg-sunken"}`}
                      style={{ width: CELL }}
                    >
                      <div className="flex items-center justify-center" style={{ height: Math.round(THUMB * 1.414), width: Math.round(THUMB * 1.414) }}>
                        <div className="transition-transform" style={{ transform: `rotate(${it.rotate}deg)` }}>
                          {it.kind === "page" ? (
                            <PageThumb path={sources[it.src] ?? path} page={it.page} width={THUMB} />
                          ) : (
                            <div className="rounded-[3px] bg-white shadow-[0_1px_3px_rgb(0_0_0/0.18)]" style={{ width: THUMB, height: Math.round((THUMB * it.height) / it.width) }} aria-label={t("organize.blank")} />
                          )}
                        </div>
                      </div>
                      <span className="text-[11px] text-subtle">
                        {index + 1}
                        {it.kind === "page" && it.src > 0 && ` · ${baseName(sources[it.src] ?? "")}`}
                        {it.kind === "blank" && ` · ${t("organize.blank")}`}
                      </span>
                    </div>
                  );
                })}
              </div>
            ))}
          </div>
        </div>
        <aside className="flex w-[280px] shrink-0 flex-col gap-4 overflow-y-auto border-l border-line bg-surface p-5 text-[13px]">
          <h2 className="text-sm font-semibold">{t("organize.help_title")}</h2>
          <ul className="flex list-disc flex-col gap-1.5 pl-4 text-muted">
            <li>{t("organize.help_select")}</li>
            <li>{t("organize.help_drag")}</li>
            <li>{t("organize.help_keys")}</li>
          </ul>
          {error && <p role="alert" className="text-xs text-danger">{error}</p>}
          <JobQueue toolId="organize" />
        </aside>
      </div>
    </div>
  );
}
