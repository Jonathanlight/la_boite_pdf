/**
 * Écran « Modifier » : éditeur de calques (texte, images, formes, main
 * levée, surlignage) posés sur les pages, avec ordre, annuler / rétablir
 * et enregistrement d'une copie.
 */
import { useCallback, useEffect, useState } from "react";
import { useTranslation } from "react-i18next";

import { EditOverlay, imagePreview, type EditTool } from "@/components/edit/EditOverlay";
import { Icon, ICONS } from "@/components/Icon";
import { JobQueue } from "@/components/JobQueue";
import { PageGrid } from "@/components/PageGrid";
import { pageSize } from "@/components/signature/SignOverlay";
import { Viewer, type OverlayArgs } from "@/components/Viewer";
import { bridge, isErrorPayload } from "@/lib/bridge";
import { getDocument } from "@/lib/render";
import { newLayer, toEditOptions, useEditing, type FontFamily, type Layer, type TextAlign } from "@/stores/editing";
import { useJobs } from "@/stores/jobs";
import { usePasswords } from "@/stores/passwords";
import { baseName, useUi } from "@/stores/ui";

const TOOLS: { id: EditTool; key: string; icon: string }[] = [
  { id: "select", key: "v", icon: "M5 3l14 8-6 1.5L10 19z" },
  { id: "text", key: "t", icon: "M5 5h14M12 5v14M9 19h6" },
  { id: "rect", key: "r", icon: "M4 6h16v12H4z" },
  { id: "ellipse", key: "e", icon: "M12 5c4.4 0 8 3.1 8 7s-3.6 7-8 7-8-3.1-8-7 3.6-7 8-7z" },
  { id: "line", key: "l", icon: "M5 19L19 5" },
  { id: "arrow", key: "a", icon: "M5 19L19 5M10 5h9v9" },
  { id: "draw", key: "d", icon: "M3 17c3-6 5-6 7-2s4 4 7-3 4-4 4-4" },
  { id: "highlight", key: "h", icon: "M9 15l-3 3h5M9 15l7-7 3 3-7 7zM9 15l3 3" },
];

const IMAGE_ICON = "M4 5h16v14H4zM4 15l5-5 4 4 3-3 4 4";

export function EditScreen({ path }: { path: string }) {
  const { t } = useTranslation();
  const go = useUi((s) => s.go);
  const editing = useEditing();
  const addJob = useJobs((s) => s.add);
  const [pages, setPages] = useState(0);
  const [current, setCurrent] = useState(1);
  const [goTo, setGoTo] = useState<{ page: number; seq: number }>();
  const [tool, setTool] = useState<EditTool>("select");
  const [message, setMessage] = useState<string | null>(null);
  // Réglages appliqués aux prochains calques.
  const [textStyle, setTextStyle] = useState({ color: "#17181C", size: 14, family: "helvetica" as FontFamily, bold: false, italic: false, align: "left" as TextAlign });
  const [shapeStyle, setShapeStyle] = useState({ color: "#C0392B", fill: null as string | null, strokeWidth: 2 });
  const [highlightColor, setHighlightColor] = useState("#FFE600");

  const input = useCallback(() => {
    const password = usePasswords.getState().get(path);
    return password !== undefined ? { path, password } : { path };
  }, [path]);

  useEffect(() => {
    useEditing.getState().reset();
  }, [path]);

  const selected = editing.layers.find((l) => l.id === editing.selected) ?? null;

  const defaults: Partial<Layer> =
    tool === "text" ? textStyle : tool === "highlight" ? { color: highlightColor, opacity: 0.6 } : tool === "select" ? {} : { ...shapeStyle, fill: tool === "line" || tool === "arrow" || tool === "draw" ? null : shapeStyle.fill };

  const onCreated = useCallback((layer: Layer) => {
    setTool("select");
    if (layer.kind === "text") {
      window.setTimeout(() => document.getElementById("edit-text")?.focus(), 30);
    }
  }, []);

  const addImage = async () => {
    const [file] = await bridge.pickFiles(["png", "jpg", "jpeg", "webp"], false);
    if (!file) return;
    try {
      const url = await imagePreview(file);
      const img = new Image();
      img.src = url;
      await img.decode();
      const doc = await getDocument(path);
      const size = await pageSize(doc, current);
      const width = Math.min(220, size.w * 0.6);
      const height = width * (img.naturalHeight / Math.max(1, img.naturalWidth));
      const layer = { ...newLayer("image", current, (size.w - width) / 2 / size.w, (size.h - height) / 2 / size.h, width, height), path: file };
      editing.add(layer);
      setTool("select");
    } catch (e) {
      setMessage(isErrorPayload(e) ? t(`errors.${e.code}`, { defaultValue: e.message }) : String(e));
    }
  };

  // Raccourcis : outils (V, T, R…), Suppr, flèches, ⌘Z / ⇧⌘Z, ⌘D, Échap.
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      const tag = (e.target as HTMLElement | null)?.tagName;
      if (tag === "INPUT" || tag === "TEXTAREA" || tag === "SELECT") return;
      const s = useEditing.getState();
      const mod = e.metaKey || e.ctrlKey;
      if (mod && e.key.toLowerCase() === "z") {
        e.preventDefault();
        if (e.shiftKey) s.redo();
        else s.undo();
        return;
      }
      const sel = s.layers.find((l) => l.id === s.selected);
      if (mod && e.key.toLowerCase() === "d" && sel) {
        e.preventDefault();
        s.add({ ...sel, id: crypto.randomUUID(), x: sel.x + 0.02, y: sel.y + 0.02 });
        return;
      }
      if (!mod && !e.altKey) {
        const hit = TOOLS.find((x) => x.key === e.key.toLowerCase());
        if (hit) {
          setTool(hit.id);
          return;
        }
      }
      if (e.key === "Escape") {
        setTool("select");
        s.select(null);
        return;
      }
      if (!sel) return;
      if (e.key === "Delete" || e.key === "Backspace") {
        e.preventDefault();
        s.remove(sel.id);
      } else if (e.key.startsWith("Arrow")) {
        e.preventDefault();
        const step = (e.shiftKey ? 10 : 1) / 600;
        const dx = e.key === "ArrowLeft" ? -step : e.key === "ArrowRight" ? step : 0;
        const dy = e.key === "ArrowUp" ? -step : e.key === "ArrowDown" ? step : 0;
        s.patch(sel.id, { x: sel.x + dx, y: sel.y + dy });
      }
    };
    window.addEventListener("keydown", onKey);
    return () => {
      window.removeEventListener("keydown", onKey);
    };
  }, []);

  const save = async () => {
    setMessage(null);
    try {
      const id = await bridge.submitJob("edit", [input()], toEditOptions(editing.layers), { suffix: "_modifie" });
      addJob(id, "edit", [path], true);
    } catch (e) {
      setMessage(isErrorPayload(e) ? t(`errors.${e.code}`, { defaultValue: e.message }) : String(e));
    }
  };

  /** Modifie le calque sélectionné et, pour les prochains, le style courant. */
  const style = (patch: Partial<Layer>) => {
    if (selected) editing.patch(selected.id, patch);
    const kind = selected?.kind ?? tool;
    if (kind === "text") setTextStyle((s) => ({ ...s, ...(patch as Partial<typeof s>) }));
    else if (kind === "highlight" && patch.color) setHighlightColor(patch.color);
    else if (kind !== "select" && kind !== "image") {
      setShapeStyle((s) => ({ ...s, ...("color" in patch && patch.color ? { color: patch.color } : {}), ...("fill" in patch ? { fill: patch.fill ?? null } : {}), ...(patch.strokeWidth ? { strokeWidth: patch.strokeWidth } : {}) }));
    }
  };

  const overlay = useCallback(
    ({ doc, page, width }: OverlayArgs) => <EditOverlay doc={doc} page={page} width={width} tool={tool} defaults={defaults} onCreated={onCreated} />,
    // `defaults` dérive de l'outil et des styles.
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [tool, textStyle, shapeStyle, highlightColor, onCreated],
  );
  const onLoaded = useCallback((n: number) => {
    setPages(n);
  }, []);
  const onPageChange = useCallback((n: number) => {
    setCurrent(n);
  }, []);

  const kind = selected?.kind ?? (tool === "select" ? null : tool);
  const view: Partial<Layer> = selected ?? (kind === "text" ? textStyle : kind === "highlight" ? { color: highlightColor } : shapeStyle);
  const pageLayers = editing.layers.filter((l) => l.page === current);

  return (
    <div className="flex min-w-0 flex-1 flex-col">
      <header className="flex h-14 shrink-0 items-center gap-3 border-b border-line bg-surface px-4">
        <button type="button" aria-label={t("nav.back")} onClick={() => { go({ name: "home" }); }} className="flex size-9 items-center justify-center rounded-lg hover:bg-sunken">
          <Icon d={ICONS.back} />
        </button>
        <div className="flex min-w-0 flex-col">
          <h1 className="truncate text-sm font-semibold" title={path}>{baseName(path)}</h1>
          <p className="text-xs text-subtle">{t("tools.edit.name")}{pages > 0 && ` · ${t("files.pages", { count: pages })}`}</p>
        </div>
        <div className="ml-4 flex gap-1">
          <button type="button" aria-label={t("sign.undo")} title={`${t("sign.undo")} (⌘Z)`} disabled={editing.past.length === 0} onClick={editing.undo} className="flex size-9 items-center justify-center rounded-lg hover:bg-sunken disabled:opacity-35">
            <Icon d="M9 14L4 9l5-5M4 9h11a5 5 0 0 1 0 10h-3" />
          </button>
          <button type="button" aria-label={t("sign.redo")} title={`${t("sign.redo")} (⇧⌘Z)`} disabled={editing.future.length === 0} onClick={editing.redo} className="flex size-9 items-center justify-center rounded-lg hover:bg-sunken disabled:opacity-35">
            <Icon d="M15 14l5-5-5-5M20 9H9a5 5 0 0 0 0 10h3" />
          </button>
        </div>
        <div role="toolbar" aria-label={t("edit.tools")} className="ml-2 flex gap-0.5 border-l border-line pl-3">
          {TOOLS.map((x) => (
            <button
              key={x.id}
              type="button"
              aria-pressed={tool === x.id}
              title={`${t(`edit.tool_${x.id}`)} (${x.key.toUpperCase()})`}
              aria-label={t(`edit.tool_${x.id}`)}
              onClick={() => { setTool(x.id); }}
              className={`flex size-9 items-center justify-center rounded-lg ${tool === x.id ? "bg-accent-soft text-accent-text" : "hover:bg-sunken"}`}
            >
              <Icon d={x.icon} size={17} />
            </button>
          ))}
          <button type="button" title={t("edit.tool_image")} aria-label={t("edit.tool_image")} onClick={() => void addImage()} className="flex size-9 items-center justify-center rounded-lg hover:bg-sunken">
            <Icon d={IMAGE_ICON} size={17} />
          </button>
        </div>
        <button type="button" disabled={editing.layers.length === 0} onClick={() => void save()} className="ml-auto h-9 rounded-[10px] bg-accent px-4 text-[13px] font-semibold text-on-accent hover:bg-accent-hover disabled:opacity-40">
          {t("edit.save")}
        </button>
      </header>

      <div className="flex min-h-0 flex-1">
        <aside aria-label={t("viewer.pages")} className="w-[168px] shrink-0 border-r border-line bg-sidebar">
          {pages > 0 && <PageGrid path={path} pageCount={pages} thumbWidth={96} selected={current} onSelect={(p) => { setGoTo({ page: p, seq: Date.now() }); }} />}
        </aside>
        <section className="min-w-0 flex-1">
          <Viewer path={path} onLoaded={onLoaded} renderOverlay={overlay} onPageChange={onPageChange} {...(goTo ? { goTo } : {})} />
        </section>

        <aside aria-label={t("edit.inspector")} className="flex w-[300px] shrink-0 flex-col gap-4 overflow-y-auto border-l border-line bg-surface p-[18px] text-[13px]">
          {kind ? (
            <section className="flex flex-col gap-3">
              <div className="flex items-center">
                <h2 className="text-sm font-semibold">{selected ? t(`edit.kind_${selected.kind}`) : t("edit.next_style", { tool: t(`edit.tool_${kind}`) })}</h2>
                {selected && (
                  <button type="button" onClick={() => { editing.remove(selected.id); }} className="ml-auto text-danger hover:underline">{t("vault.delete")}</button>
                )}
              </div>

              {kind === "text" && (
                <>
                  {selected && (
                    <textarea
                      id="edit-text"
                      value={selected.text}
                      rows={4}
                      maxLength={20000}
                      placeholder={t("edit.type_here")}
                      onChange={(e) => { editing.live(editing.layers.map((l) => (l.id === selected.id ? { ...l, text: e.target.value } : l))); }}
                      onFocus={() => { editing.begin(); }}
                      className="rounded-lg border border-line-strong bg-surface p-2 outline-none focus:border-accent"
                    />
                  )}
                  <div className="flex gap-2">
                    <select aria-label={t("edit.font")} value={view.family} onChange={(e) => { style({ family: e.target.value as FontFamily }); }} className="h-9 flex-1 rounded-lg border border-line-strong bg-surface px-2">
                      <option value="helvetica">Helvetica</option>
                      <option value="times">Times</option>
                      <option value="courier">Courier</option>
                    </select>
                    <input aria-label={t("edit.size")} type="number" min={4} max={200} value={view.size} onChange={(e) => { const v = Number(e.target.value); if (v >= 4 && v <= 200) style({ size: v }); }} className="h-9 w-16 rounded-lg border border-line-strong bg-surface px-2" />
                  </div>
                  <div className="flex gap-1">
                    <button type="button" aria-pressed={view.bold} onClick={() => { style({ bold: !view.bold }); }} className={`size-9 rounded-lg font-bold ${view.bold ? "bg-accent-soft text-accent-text" : "hover:bg-sunken"}`} aria-label={t("edit.bold")}>B</button>
                    <button type="button" aria-pressed={view.italic} onClick={() => { style({ italic: !view.italic }); }} className={`size-9 rounded-lg italic ${view.italic ? "bg-accent-soft text-accent-text" : "hover:bg-sunken"}`} aria-label={t("edit.italic")}>I</button>
                    {(["left", "center", "right"] as const).map((a) => (
                      <button key={a} type="button" aria-pressed={view.align === a} aria-label={t(`edit.align_${a}`)} onClick={() => { style({ align: a }); }} className={`flex size-9 items-center justify-center rounded-lg ${view.align === a ? "bg-accent-soft text-accent-text" : "hover:bg-sunken"}`}>
                        <Icon d={a === "left" ? "M4 6h16M4 10h10M4 14h16M4 18h10" : a === "center" ? "M4 6h16M7 10h10M4 14h16M7 18h10" : "M4 6h16M10 10h10M4 14h16M10 18h10"} size={16} />
                      </button>
                    ))}
                  </div>
                  <p className="text-xs text-subtle">{t("edit.text_note")}</p>
                </>
              )}

              {kind !== "image" && (
                <label className="flex items-center gap-2">
                  <span className="w-24 text-muted">{kind === "text" || kind === "highlight" ? t("edit.color") : t("edit.stroke")}</span>
                  <input type="color" value={view.color} onChange={(e) => { style({ color: e.target.value }); }} className="h-8 w-12 cursor-pointer rounded border border-line-strong bg-surface" />
                </label>
              )}
              {(kind === "rect" || kind === "ellipse") && (
                <label className="flex items-center gap-2">
                  <span className="w-24 text-muted">{t("edit.fill")}</span>
                  <input type="checkbox" checked={view.fill != null} onChange={(e) => { style({ fill: e.target.checked ? "#F5D0CB" : null }); }} className="size-4" />
                  {view.fill != null && <input type="color" value={view.fill} onChange={(e) => { style({ fill: e.target.value }); }} className="h-8 w-12 cursor-pointer rounded border border-line-strong bg-surface" />}
                </label>
              )}
              {(kind === "rect" || kind === "ellipse" || kind === "line" || kind === "arrow" || kind === "draw") && (
                <label className="flex items-center gap-2">
                  <span className="w-24 text-muted">{t("edit.thickness")}</span>
                  <input type="range" min={0.5} max={12} step={0.5} value={view.strokeWidth} onChange={(e) => { style({ strokeWidth: Number(e.target.value) }); }} className="flex-1" />
                  <span className="w-10 text-right tabular-nums">{view.strokeWidth} pt</span>
                </label>
              )}
              {selected && (
                <>
                  <label className="flex items-center gap-2">
                    <span className="w-24 text-muted">{t("edit.opacity")}</span>
                    <input type="range" min={0.1} max={1} step={0.05} value={selected.opacity} onChange={(e) => { editing.patch(selected.id, { opacity: Number(e.target.value) }); }} className="flex-1" />
                    <span className="w-10 text-right tabular-nums">{Math.round(selected.opacity * 100)} %</span>
                  </label>
                  <label className="flex items-center gap-2">
                    <span className="w-24 text-muted">{t("sign.rotation")}</span>
                    <input type="number" value={selected.rotation} step={15} onChange={(e) => { editing.patch(selected.id, { rotation: ((Number(e.target.value) % 360) + 360) % 360 }); }} className="h-8 w-20 rounded-lg border border-line-strong bg-surface px-2" />°
                  </label>
                  <div className="flex flex-wrap gap-1">
                    {([
                      [Infinity, "edit.to_front"],
                      [1, "edit.forward"],
                      [-1, "edit.backward"],
                      [-Infinity, "edit.to_back"],
                    ] as const).map(([d, key]) => (
                      <button key={key} type="button" onClick={() => { editing.reorder(selected.id, d); }} className="h-8 rounded-lg border border-line px-2.5 hover:border-line-strong">{t(key)}</button>
                    ))}
                    <button type="button" onClick={() => { editing.add({ ...selected, id: crypto.randomUUID(), x: selected.x + 0.02, y: selected.y + 0.02 }); }} className="h-8 rounded-lg border border-line px-2.5 hover:border-line-strong">{t("edit.duplicate")}</button>
                  </div>
                </>
              )}
            </section>
          ) : (
            <p className="rounded-[10px] bg-sunken p-3 text-xs leading-relaxed text-muted">{t("edit.hint")}</p>
          )}

          <section className="flex flex-col gap-1.5 border-t border-line pt-4">
            <h2 className="text-sm font-semibold">{t("edit.layers", { n: current })}</h2>
            {pageLayers.length === 0 ? (
              <p className="text-xs text-subtle">{t("edit.no_layers")}</p>
            ) : (
              <ul className="flex flex-col-reverse gap-1">
                {pageLayers.map((l) => (
                  <li key={l.id}>
                    <button type="button" onClick={() => { editing.select(l.id); }} className={`flex h-8 w-full items-center gap-2 rounded-lg px-2 text-left ${editing.selected === l.id ? "bg-accent-soft text-accent-text" : "hover:bg-sunken"}`}>
                      <span className="size-3 shrink-0 rounded-sm border border-line-strong" style={{ background: l.kind === "image" ? "transparent" : (l.fill ?? l.color) }} />
                      <span className="truncate">{l.kind === "text" && l.text ? l.text : t(`edit.kind_${l.kind}`)}</span>
                    </button>
                  </li>
                ))}
              </ul>
            )}
          </section>

          {message && <p role="alert" className="text-xs text-danger">{message}</p>}
          <JobQueue toolId="edit" />
          <p className="mt-auto rounded-[10px] bg-sunken p-3 text-xs leading-relaxed text-muted">{t("edit.flatten_note")}</p>
        </aside>
      </div>
    </div>
  );
}
