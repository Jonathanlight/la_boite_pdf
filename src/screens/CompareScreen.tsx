/**
 * Écran « Comparer » : deux PDF côte à côte (défilement synchronisé,
 * différences de texte surlignées) ou superposés (différences de pixels),
 * liste des différences navigable et export d'un rapport PDF.
 */
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { useTranslation } from "react-i18next";

import { Icon, ICONS } from "@/components/Icon";
import { JobQueue } from "@/components/JobQueue";
import { Viewer, type OverlayArgs } from "@/components/Viewer";
import { bridge, isErrorPayload, type Comparison, type Difference, type RedactZone } from "@/lib/bridge";
import type { PDFDocumentProxy } from "@/lib/pdf";
import { getDocument } from "@/lib/render";
import { useJobs } from "@/stores/jobs";
import { usePasswords } from "@/stores/passwords";
import { baseName, useUi } from "@/stores/ui";

const COLORS: Record<Difference["kind"], string> = {
  added: "rgb(60 170 80 / 0.35)",
  removed: "rgb(220 60 60 / 0.35)",
  changed: "rgb(240 160 30 / 0.4)",
};

function Marks({ zones, page, width, height, selected }: { zones: { zone: RedactZone; kind: Difference["kind"]; index: number }[]; page: number; width: number; height: number; selected: number | null }) {
  return (
    <div className="pointer-events-none absolute inset-0">
      {zones
        .filter((z) => z.zone.page === page)
        .map((z, i) => (
          <div
            key={i}
            className={`absolute rounded-[1px] ${selected === z.index ? "outline outline-2 outline-accent" : ""}`}
            style={{ left: z.zone.x * width - 1, top: z.zone.y * height - 1, width: z.zone.width * width + 2, height: z.zone.height * height + 2, background: COLORS[z.kind], mixBlendMode: "multiply" }}
          />
        ))}
    </div>
  );
}

/** Rendu de l'ancienne page comparé pixel à pixel à la nouvelle. */
function PixelDiff({ oldDoc, newDoc, page, width }: { oldDoc: PDFDocumentProxy; newDoc: PDFDocumentProxy; page: number; width: number }) {
  const canvas = useRef<HTMLCanvasElement>(null);
  useEffect(() => {
    let alive = true;
    const draw = async () => {
      if (page > oldDoc.numPages) return;
      const [pa, pb] = await Promise.all([oldDoc.getPage(page), newDoc.getPage(page)]);
      const ratio = window.devicePixelRatio || 1;
      const render = async (p: typeof pa) => {
        const base = p.getViewport({ scale: 1 });
        const viewport = p.getViewport({ scale: (width / base.width) * ratio });
        const c = document.createElement("canvas");
        c.width = Math.floor(viewport.width);
        c.height = Math.floor(viewport.height);
        await p.render({ canvas: c, viewport }).promise;
        return c;
      };
      const [ca, cb] = await Promise.all([render(pa), render(pb)]);
      const out = canvas.current;
      if (!alive || !out) return;
      const w = cb.width;
      const h = cb.height;
      out.width = w;
      out.height = h;
      out.style.width = `${width}px`;
      out.style.height = `${h / ratio}px`;
      const a = ca.getContext("2d")?.getImageData(0, 0, Math.min(w, ca.width), Math.min(h, ca.height));
      const b = cb.getContext("2d")?.getImageData(0, 0, w, h);
      const ctx = out.getContext("2d");
      if (!a || !b || !ctx) return;
      const res = ctx.createImageData(w, h);
      for (let y = 0; y < h; y += 1) {
        for (let x = 0; x < w; x += 1) {
          const i = (y * w + x) * 4;
          const ia = x < a.width && y < a.height ? (y * a.width + x) * 4 : -1;
          const la = ia >= 0 ? (a.data[ia] ?? 255) + (a.data[ia + 1] ?? 255) + (a.data[ia + 2] ?? 255) : 765;
          const lb = (b.data[i] ?? 255) + (b.data[i + 1] ?? 255) + (b.data[i + 2] ?? 255);
          if (Math.abs(la - lb) < 90) continue;
          // Encre présente seulement dans l'ancienne version : rouge ; seulement dans la nouvelle : vert.
          const removed = la < lb;
          res.data[i] = removed ? 220 : 40;
          res.data[i + 1] = removed ? 40 : 160;
          res.data[i + 2] = removed ? 40 : 60;
          res.data[i + 3] = 200;
        }
      }
      ctx.putImageData(res, 0, 0);
    };
    void draw().catch(() => undefined);
    return () => {
      alive = false;
    };
  }, [oldDoc, newDoc, page, width]);
  return <canvas ref={canvas} aria-hidden="true" className="pointer-events-none absolute inset-0" />;
}

export function CompareScreen({ oldPath, newPath }: { oldPath: string; newPath: string }) {
  const { t } = useTranslation();
  const go = useUi((s) => s.go);
  const addJob = useJobs((s) => s.add);
  const [mode, setMode] = useState<"side" | "overlay">("side");
  const [result, setResult] = useState<Comparison | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [selected, setSelected] = useState<number | null>(null);
  const [filter, setFilter] = useState<"all" | Difference["kind"]>("all");
  const [sync, setSync] = useState(true);
  const [scrollA, setScrollA] = useState<{ ratio: number; seq: number }>();
  const [scrollB, setScrollB] = useState<{ ratio: number; seq: number }>();
  const [goA, setGoA] = useState<{ page: number; seq: number }>();
  const [goB, setGoB] = useState<{ page: number; seq: number }>();
  const [oldDoc, setOldDoc] = useState<PDFDocumentProxy | null>(null);

  const input = (path: string) => {
    const password = usePasswords.getState().get(path);
    return password !== undefined ? { path, password } : { path };
  };
  const errorText = (e: unknown) => (isErrorPayload(e) ? t(`errors.${e.code}`, { defaultValue: e.message }) : String(e));

  // L'écran est recréé à chaque paire de fichiers (clé) : pas de remise à zéro.
  useEffect(() => {
    void getDocument(oldPath).then(setOldDoc, () => undefined);
    // Les deux documents sont ouverts d'abord dans l'interface (mot de passe éventuel).
    void Promise.all([getDocument(oldPath), getDocument(newPath)])
      .then(() => bridge.comparePdfs(input(oldPath), input(newPath)))
      .then(setResult, (e: unknown) => {
        setError(errorText(e));
      });
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [oldPath, newPath]);

  const diffs = useMemo(() => result?.differences ?? [], [result]);
  const oldMarks = useMemo(() => diffs.flatMap((d, index) => d.old_zones.map((zone) => ({ zone, kind: d.kind, index }))), [diffs]);
  const newMarks = useMemo(() => diffs.flatMap((d, index) => d.new_zones.map((zone) => ({ zone, kind: d.kind, index }))), [diffs]);
  const shown = diffs.map((d, i) => ({ d, i })).filter(({ d }) => filter === "all" || d.kind === filter);

  const overlayOld = useCallback(
    ({ page, width, doc }: OverlayArgs) => <PageMarks doc={doc} page={page} width={width} marks={oldMarks} selected={selected} />,
    [oldMarks, selected],
  );
  const overlayNew = useCallback(
    ({ page, width, doc }: OverlayArgs) =>
      mode === "overlay" && oldDoc ? (
        <PixelDiff oldDoc={oldDoc} newDoc={doc} page={page} width={width} />
      ) : (
        <PageMarks doc={doc} page={page} width={width} marks={newMarks} selected={selected} />
      ),
    [mode, oldDoc, newMarks, selected],
  );

  const pick = (i: number) => {
    const d = diffs[i];
    if (!d) return;
    setSelected(i);
    const seq = Date.now();
    if (d.old_page) setGoA({ page: d.old_page, seq });
    if (d.new_page) setGoB({ page: d.new_page, seq });
  };

  const step = (dir: 1 | -1) => {
    if (shown.length === 0) return;
    const pos = shown.findIndex(({ i }) => i === selected);
    const next = shown[(pos + dir + shown.length) % shown.length];
    if (next) pick(next.i);
  };

  const exportReport = async () => {
    try {
      const inputs = [input(oldPath), input(newPath)];
      const id = await bridge.submitJob("compare", inputs, {}, { suffix: "_comparaison" });
      addJob(id, "compare", [newPath], false);
    } catch (e) {
      setError(errorText(e));
    }
  };

  const counts = { added: 0, removed: 0, changed: 0 };
  for (const d of diffs) counts[d.kind] += 1;

  return (
    <div className="flex min-w-0 flex-1 flex-col">
      <header className="flex h-14 shrink-0 items-center gap-3 border-b border-line bg-surface px-4">
        <button type="button" aria-label={t("nav.back")} onClick={() => { go({ name: "home" }); }} className="flex size-9 items-center justify-center rounded-lg hover:bg-sunken">
          <Icon d={ICONS.back} />
        </button>
        <div className="flex min-w-0 items-center gap-2 text-sm">
          <span className="truncate font-semibold" title={oldPath}>{baseName(oldPath)}</span>
          <span className="text-subtle">→</span>
          <span className="truncate font-semibold" title={newPath}>{baseName(newPath)}</span>
          <button type="button" aria-label={t("compare.swap")} title={t("compare.swap")} onClick={() => { go({ name: "compare", oldPath: newPath, newPath: oldPath }); }} className="flex size-8 items-center justify-center rounded-lg hover:bg-sunken">
            <Icon d="M7 7h11l-3-3M17 17H6l3 3" size={16} />
          </button>
        </div>
        <div role="tablist" aria-label={t("compare.mode")} className="ml-4 grid grid-cols-2 gap-1 rounded-[10px] bg-sunken p-1 text-[13px]">
          {(["side", "overlay"] as const).map((m) => (
            <button key={m} type="button" role="tab" aria-selected={mode === m} onClick={() => { setMode(m); }} className={`h-8 rounded-[7px] px-3 ${mode === m ? "bg-surface font-semibold shadow-card" : "text-muted hover:text-ink"}`}>
              {t(`compare.mode_${m}`)}
            </button>
          ))}
        </div>
        {mode === "side" && (
          <label className="flex items-center gap-2 text-[13px]">
            <input type="checkbox" checked={sync} onChange={(e) => { setSync(e.target.checked); }} className="size-4" />
            {t("compare.sync")}
          </label>
        )}
        <button type="button" disabled={!result} onClick={() => void exportReport()} className="ml-auto h-9 rounded-[10px] bg-accent px-4 text-[13px] font-semibold text-on-accent hover:bg-accent-hover disabled:opacity-40">
          {t("compare.export")}
        </button>
      </header>

      <div className="flex min-h-0 flex-1">
        {mode === "side" && (
          <section aria-label={baseName(oldPath)} className="min-w-0 flex-1 border-r border-line">
            <Viewer path={oldPath} renderOverlay={overlayOld} {...(goA ? { goTo: goA } : {})} {...(scrollA ? { scrollTo: scrollA } : {})} onScrollRatio={(ratio) => { if (sync) setScrollB({ ratio, seq: Date.now() }); }} />
          </section>
        )}
        <section aria-label={baseName(newPath)} className="min-w-0 flex-1">
          <Viewer path={newPath} renderOverlay={overlayNew} {...(goB ? { goTo: goB } : {})} {...(scrollB ? { scrollTo: scrollB } : {})} onScrollRatio={(ratio) => { if (sync && mode === "side") setScrollA({ ratio, seq: Date.now() }); }} />
        </section>

        <aside aria-label={t("compare.panel")} className="flex w-[300px] shrink-0 flex-col gap-3 overflow-hidden border-l border-line bg-surface p-[18px] text-[13px]">
          {error ? (
            <p role="alert" className="text-danger">{error}</p>
          ) : !result ? (
            <p className="text-muted">{t("compare.computing")}</p>
          ) : (
            <>
              <div className="flex items-center">
                <h2 className="text-sm font-semibold">{t("compare.differences", { count: diffs.length })}</h2>
                <div className="ml-auto flex gap-1">
                  <button type="button" aria-label={t("compare.previous")} onClick={() => { step(-1); }} className="flex size-8 items-center justify-center rounded-lg hover:bg-sunken"><Icon d="M15 18l-6-6 6-6" size={16} /></button>
                  <button type="button" aria-label={t("compare.next")} onClick={() => { step(1); }} className="flex size-8 items-center justify-center rounded-lg hover:bg-sunken"><Icon d="M9 18l6-6-6-6" size={16} /></button>
                </div>
              </div>
              <div className="flex flex-wrap gap-1">
                {(["all", "changed", "added", "removed"] as const).map((k) => (
                  <button key={k} type="button" aria-pressed={filter === k} onClick={() => { setFilter(k); }} className={`h-7 rounded-full border px-2.5 text-xs ${filter === k ? "border-accent bg-accent-soft text-accent-text" : "border-line hover:border-line-strong"}`}>
                    {t(`compare.filter_${k}`)}{k !== "all" && ` · ${counts[k]}`}
                  </button>
                ))}
              </div>
              {result.approximate && <p className="rounded-lg bg-warning-soft p-2 text-xs text-warning">{t("compare.approximate")}</p>}
              {diffs.length === 0 ? (
                <p className="text-muted">{t("compare.identical")}</p>
              ) : (
                <ul className="-mx-2 flex min-h-0 flex-1 flex-col gap-0.5 overflow-y-auto">
                  {shown.map(({ d, i }) => (
                    <li key={i}>
                      <button type="button" onClick={() => { pick(i); }} aria-current={selected === i} className={`flex w-full flex-col gap-0.5 rounded-lg px-2 py-1.5 text-left ${selected === i ? "bg-accent-soft" : "hover:bg-sunken"}`}>
                        <span className="flex items-center gap-2 text-xs">
                          <span className="size-2.5 rounded-sm" style={{ background: COLORS[d.kind] }} />
                          <span className="font-medium">{t(`compare.kind_${d.kind}`)}</span>
                          <span className="ml-auto text-subtle">p. {d.old_page ?? "–"} / {d.new_page ?? "–"}</span>
                        </span>
                        {d.old_text && <span className="line-clamp-2 text-xs text-danger line-through">{d.old_text}</span>}
                        {d.new_text && <span className="line-clamp-2 text-xs text-success">{d.new_text}</span>}
                      </button>
                    </li>
                  ))}
                </ul>
              )}
              {mode === "overlay" && <p className="rounded-lg bg-sunken p-2 text-xs text-muted">{t("compare.overlay_hint")}</p>}
            </>
          )}
          <JobQueue toolId="compare" />
        </aside>
      </div>
    </div>
  );
}

/** Surlignage des différences sur une page, à la taille affichée. */
function PageMarks({ doc, page, width, marks, selected }: { doc: PDFDocumentProxy; page: number; width: number; marks: { zone: RedactZone; kind: Difference["kind"]; index: number }[]; selected: number | null }) {
  const [height, setHeight] = useState<number | null>(null);
  useEffect(() => {
    let alive = true;
    void doc.getPage(page).then((p) => {
      const vp = p.getViewport({ scale: 1 });
      if (alive) setHeight((width * vp.height) / vp.width);
    });
    return () => {
      alive = false;
    };
  }, [doc, page, width]);
  if (height === null) return null;
  return <Marks zones={marks} page={page} width={width} height={height} selected={selected} />;
}
