/**
 * Écran « Censurer » : zones tracées à la souris et recherche (texte,
 * expression régulière, e-mails, téléphones, IBAN). Les occurrences sont
 * montrées et décochables avant d'appliquer. L'application supprime
 * réellement le texte et les pixels (voir `pdf_core::tools::redact`).
 */
import { useCallback, useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";

import { Icon, ICONS } from "@/components/Icon";
import { JobQueue } from "@/components/JobQueue";
import { PageGrid } from "@/components/PageGrid";
import { pageSize } from "@/components/signature/SignOverlay";
import { Viewer, type OverlayArgs } from "@/components/Viewer";
import { bridge, isErrorPayload, type RedactPattern, type RedactZone } from "@/lib/bridge";
import type { PDFDocumentProxy } from "@/lib/pdf";
import { useJobs } from "@/stores/jobs";
import { usePasswords } from "@/stores/passwords";
import { baseName, useUi } from "@/stores/ui";

interface DrawnZone extends RedactZone {
  id: string;
}

interface Found {
  id: string;
  page: number;
  text: string;
  zones: RedactZone[];
  on: boolean;
}

function RedactOverlay({
  doc,
  page,
  width,
  zones,
  found,
  onAdd,
  onRemove,
  onToggle,
}: {
  doc: PDFDocumentProxy;
  page: number;
  width: number;
  zones: DrawnZone[];
  found: Found[];
  onAdd: (z: RedactZone) => void;
  onRemove: (id: string) => void;
  onToggle: (id: string) => void;
}) {
  const { t } = useTranslation();
  const [size, setSize] = useState<{ w: number; h: number } | null>(null);
  const [draft, setDraft] = useState<{ x0: number; y0: number; x1: number; y1: number } | null>(null);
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
  const height = (width * size.h) / size.w;

  const at = (e: React.PointerEvent) => {
    const r = area.current?.getBoundingClientRect();
    return {
      x: Math.max(0, Math.min(1, (e.clientX - (r?.left ?? 0)) / width)),
      y: Math.max(0, Math.min(1, (e.clientY - (r?.top ?? 0)) / height)),
    };
  };
  const box = (z: RedactZone) => ({ left: z.x * width, top: z.y * height, width: z.width * width, height: z.height * height });

  return (
    <div
      ref={area}
      className="absolute inset-0 cursor-crosshair"
      onPointerDown={(e) => {
        if ((e.target as HTMLElement).closest("button")) return;
        e.currentTarget.setPointerCapture(e.pointerId);
        const p = at(e);
        setDraft({ x0: p.x, y0: p.y, x1: p.x, y1: p.y });
      }}
      onPointerMove={(e) => {
        if (!draft) return;
        const p = at(e);
        setDraft({ ...draft, x1: p.x, y1: p.y });
      }}
      onPointerUp={() => {
        if (draft) {
          const z = { page, x: Math.min(draft.x0, draft.x1), y: Math.min(draft.y0, draft.y1), width: Math.abs(draft.x1 - draft.x0), height: Math.abs(draft.y1 - draft.y0) };
          if (z.width * width > 4 && z.height * height > 4) onAdd(z);
        }
        setDraft(null);
      }}
    >
      {found
        .filter((f) => f.page === page)
        .flatMap((f) =>
          f.zones.map((z, i) => (
            <button
              key={`${f.id}-${i}`}
              type="button"
              title={f.text}
              aria-pressed={f.on}
              aria-label={t("redact.toggle_match", { text: f.text })}
              onClick={() => { onToggle(f.id); }}
              className={`absolute rounded-[1px] ${f.on ? "bg-black/85 outline outline-2 outline-danger" : "outline outline-1 outline-dashed outline-danger/70"}`}
              style={box(z)}
            />
          )),
        )}
      {zones
        .filter((z) => z.page === page)
        .map((z) => (
          <div key={z.id} className="group absolute bg-black/85 outline outline-2 outline-danger" style={box(z)}>
            <button
              type="button"
              aria-label={t("redact.remove_zone")}
              onClick={() => { onRemove(z.id); }}
              className="absolute -right-2.5 -top-2.5 hidden size-5 items-center justify-center rounded-full bg-danger text-surface group-hover:flex"
            >
              <Icon d={ICONS.close} size={12} />
            </button>
          </div>
        ))}
      {draft && (
        <div
          aria-hidden="true"
          className="pointer-events-none absolute border border-dashed border-danger bg-black/40"
          style={box({ page, x: Math.min(draft.x0, draft.x1), y: Math.min(draft.y0, draft.y1), width: Math.abs(draft.x1 - draft.x0), height: Math.abs(draft.y1 - draft.y0) })}
        />
      )}
    </div>
  );
}

export function RedactScreen({ path }: { path: string }) {
  const { t } = useTranslation();
  const go = useUi((s) => s.go);
  const addJob = useJobs((s) => s.add);
  const [pages, setPages] = useState(0);
  const [current, setCurrent] = useState(1);
  const [goTo, setGoTo] = useState<{ page: number; seq: number }>();
  const [zones, setZones] = useState<DrawnZone[]>([]);
  const [found, setFound] = useState<Found[]>([]);
  const [presets, setPresets] = useState({ email: false, phone: false, iban: false });
  const [text, setText] = useState("");
  const [regex, setRegex] = useState("");
  const [searching, setSearching] = useState(false);
  const [searched, setSearched] = useState(false);
  const [cleanMetadata, setCleanMetadata] = useState(true);
  const [message, setMessage] = useState<string | null>(null);

  const input = useCallback(() => {
    const password = usePasswords.getState().get(path);
    return password !== undefined ? { path, password } : { path };
  }, [path]);

  const errorText = (e: unknown) => (isErrorPayload(e) ? t(`errors.${e.code}`, { defaultValue: e.message }) : String(e));

  const patterns: RedactPattern[] = [
    ...(presets.email ? [{ kind: "email" } as const] : []),
    ...(presets.phone ? [{ kind: "phone" } as const] : []),
    ...(presets.iban ? [{ kind: "iban" } as const] : []),
    ...(text.trim() ? [{ kind: "text", value: text.trim(), ignore_case: true } as const] : []),
    ...(regex.trim() ? [{ kind: "regex", value: regex.trim() } as const] : []),
  ];

  const search = async () => {
    setMessage(null);
    setSearching(true);
    try {
      const matches = await bridge.findRedactions(input(), patterns);
      setFound(matches.map((m, i) => ({ ...m, id: `${i}`, on: true })));
      setSearched(true);
    } catch (e) {
      setMessage(errorText(e));
    } finally {
      setSearching(false);
    }
  };

  const chosen: RedactZone[] = [...zones.map((z) => ({ page: z.page, x: z.x, y: z.y, width: z.width, height: z.height })), ...found.filter((f) => f.on).flatMap((f) => f.zones)];

  const apply = async () => {
    setMessage(null);
    try {
      const id = await bridge.submitJob("redact", [input()], { zones: chosen, patterns: [], clean_metadata: cleanMetadata, dpi: 200 }, { suffix: "_censure" });
      addJob(id, "redact", [path], true);
    } catch (e) {
      setMessage(errorText(e));
    }
  };

  const overlay = useCallback(
    ({ doc, page, width }: OverlayArgs) => (
      <RedactOverlay
        doc={doc}
        page={page}
        width={width}
        zones={zones}
        found={found}
        onAdd={(z) => { setZones((all) => [...all, { ...z, id: crypto.randomUUID() }]); }}
        onRemove={(id) => { setZones((all) => all.filter((z) => z.id !== id)); }}
        onToggle={(id) => { setFound((all) => all.map((f) => (f.id === id ? { ...f, on: !f.on } : f))); }}
      />
    ),
    [zones, found],
  );
  const onLoaded = useCallback((n: number) => {
    setPages(n);
  }, []);
  const onPageChange = useCallback((n: number) => {
    setCurrent(n);
  }, []);
  const pagesTouched = new Set(chosen.map((z) => z.page)).size;

  return (
    <div className="flex min-w-0 flex-1 flex-col">
      <header className="flex h-14 shrink-0 items-center gap-3 border-b border-line bg-surface px-4">
        <button type="button" aria-label={t("nav.back")} onClick={() => { go({ name: "home" }); }} className="flex size-9 items-center justify-center rounded-lg hover:bg-sunken">
          <Icon d={ICONS.back} />
        </button>
        <div className="flex min-w-0 flex-col">
          <h1 className="truncate text-sm font-semibold" title={path}>{baseName(path)}</h1>
          <p className="text-xs text-subtle">{t("tools.redact.name")}{pages > 0 && ` · ${t("files.pages", { count: pages })}`}</p>
        </div>
        <span className="ml-4 text-xs text-muted">{t("redact.draw_hint")}</span>
        <button type="button" disabled={chosen.length === 0} onClick={() => void apply()} className="ml-auto h-9 rounded-[10px] bg-danger px-4 text-[13px] font-semibold text-surface hover:opacity-90 disabled:opacity-40">
          {t("redact.apply", { count: chosen.length })}
        </button>
      </header>

      <div className="flex min-h-0 flex-1">
        <aside aria-label={t("viewer.pages")} className="w-[168px] shrink-0 border-r border-line bg-sidebar">
          {pages > 0 && <PageGrid path={path} pageCount={pages} thumbWidth={96} selected={current} onSelect={(p) => { setGoTo({ page: p, seq: Date.now() }); }} />}
        </aside>
        <section className="min-w-0 flex-1">
          <Viewer path={path} onLoaded={onLoaded} renderOverlay={overlay} onPageChange={onPageChange} {...(goTo ? { goTo } : {})} />
        </section>

        <aside aria-label={t("redact.panel")} className="flex w-[300px] shrink-0 flex-col gap-4 overflow-y-auto border-l border-line bg-surface p-[18px] text-[13px]">
          <section className="flex flex-col gap-2.5">
            <h2 className="text-sm font-semibold">{t("redact.search")}</h2>
            {(["email", "phone", "iban"] as const).map((k) => (
              <label key={k} className="flex items-center gap-2">
                <input type="checkbox" checked={presets[k]} onChange={(e) => { setPresets((p) => ({ ...p, [k]: e.target.checked })); }} className="size-4" />
                {t(`redact.preset_${k}`)}
              </label>
            ))}
            <label className="flex flex-col gap-1">
              <span className="text-muted">{t("redact.text")}</span>
              <input value={text} maxLength={200} onChange={(e) => { setText(e.target.value); }} onKeyDown={(e) => { if (e.key === "Enter" && patterns.length > 0) void search(); }} className="h-9 rounded-lg border border-line-strong bg-surface px-2.5 outline-none focus:border-accent" />
            </label>
            <details>
              <summary className="cursor-pointer text-muted">{t("redact.advanced")}</summary>
              <label className="mt-2 flex flex-col gap-1">
                <span className="text-muted">{t("redact.regex")}</span>
                <input value={regex} maxLength={300} spellCheck={false} placeholder="\bDOSSIER-\d+\b" onChange={(e) => { setRegex(e.target.value); }} className="h-9 rounded-lg border border-line-strong bg-surface px-2.5 font-mono text-xs outline-none focus:border-accent" />
              </label>
            </details>
            <button type="button" disabled={patterns.length === 0 || searching} onClick={() => void search()} className="h-9 rounded-[10px] border border-line-strong font-medium hover:bg-sunken disabled:opacity-40">
              {searching ? "…" : t("redact.find")}
            </button>
          </section>

          {searched && (
            <section className="flex flex-col gap-1.5 border-t border-line pt-4">
              <div className="flex items-center">
                <h2 className="text-sm font-semibold">{t("redact.results", { count: found.length })}</h2>
                {found.length > 0 && (
                  <button type="button" onClick={() => { const all = found.every((f) => f.on); setFound(found.map((f) => ({ ...f, on: !all }))); }} className="ml-auto text-accent-text hover:underline">
                    {found.every((f) => f.on) ? t("redact.none") : t("redact.all")}
                  </button>
                )}
              </div>
              <ul className="flex max-h-72 flex-col gap-0.5 overflow-y-auto">
                {found.map((f) => (
                  <li key={f.id} className="flex items-center gap-2">
                    <input type="checkbox" aria-label={f.text} checked={f.on} onChange={() => { setFound((all) => all.map((x) => (x.id === f.id ? { ...x, on: !x.on } : x))); }} className="size-4 shrink-0" />
                    <button type="button" onClick={() => { setGoTo({ page: f.page, seq: Date.now() }); }} className="flex min-w-0 flex-1 items-center gap-2 rounded px-1 py-0.5 text-left hover:bg-sunken">
                      <span className="truncate font-mono text-xs">{f.text}</span>
                      <span className="ml-auto shrink-0 text-xs text-subtle">p. {f.page}</span>
                    </button>
                  </li>
                ))}
              </ul>
            </section>
          )}

          {zones.length > 0 && (
            <section className="flex items-center gap-2 border-t border-line pt-4">
              <span>{t("redact.zones", { count: zones.length })}</span>
              <button type="button" onClick={() => { setZones([]); }} className="ml-auto text-danger hover:underline">{t("redact.clear")}</button>
            </section>
          )}

          <label className="flex items-start gap-2 border-t border-line pt-4">
            <input type="checkbox" checked={cleanMetadata} onChange={(e) => { setCleanMetadata(e.target.checked); }} className="mt-0.5 size-4" />
            <span>{t("redact.clean_metadata")}<span className="block text-xs text-muted">{t("redact.clean_metadata_hint")}</span></span>
          </label>

          {message && <p role="alert" className="text-xs text-danger">{message}</p>}
          <JobQueue toolId="redact" />

          <div className="mt-auto rounded-[10px] bg-warning-soft p-3 text-xs leading-relaxed text-warning">
            <strong>{t("redact.warning_title")}</strong> {t("redact.warning_body", { count: pagesTouched })}
          </div>
        </aside>
      </div>
    </div>
  );
}
