/**
 * Écran « Formulaires » : remplir les champs directement sur la page,
 * en créer (tracé ou détection automatique des traits et des cases),
 * poser une signature de la bibliothèque dans un champ de signature,
 * puis enregistrer une copie, aplatie si demandé.
 */
import { useCallback, useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";

import { Icon, ICONS } from "@/components/Icon";
import { JobQueue } from "@/components/JobQueue";
import { Modal } from "@/components/Modal";
import { PageGrid } from "@/components/PageGrid";
import { LockPanel } from "@/components/signature/LockPanel";
import { pageSize } from "@/components/signature/SignOverlay";
import { SignatureThumb } from "@/components/signature/SignatureThumb";
import { Viewer, type OverlayArgs } from "@/components/Viewer";
import { bridge, isErrorPayload, type FieldInfo, type FieldKind, type NewField } from "@/lib/bridge";
import type { PDFDocumentProxy } from "@/lib/pdf";
import { getDocument } from "@/lib/render";
import { svgDataUrl, aspectOf } from "@/lib/signature/svg";
import { useJobs } from "@/stores/jobs";
import { usePasswords } from "@/stores/passwords";
import { baseName, useUi } from "@/stores/ui";
import { useVault } from "@/stores/vault";

type Value = boolean | string | string[];
type CreatableKind = "text" | "date" | "checkbox" | "radio" | "combo" | "signature";

interface Created extends NewField {
  id: string;
}

interface Stamp {
  field: string;
  page: number;
  x: number;
  y: number;
  width: number;
  height: number;
  svg: string;
  color: string;
}

/** Champ affiché : existant ou créé dans cette session. */
interface Shown {
  key: string;
  name: string;
  kind: FieldKind;
  page: number;
  x: number;
  y: number;
  width: number;
  height: number;
  options: string[];
  onValue: string | null;
  readonly: boolean;
  multiline: boolean;
  created: boolean;
}

const CREATE_KINDS: CreatableKind[] = ["text", "date", "checkbox", "radio", "combo", "signature"];

function FormsOverlay({
  doc,
  page,
  width,
  mode,
  fields,
  values,
  stamps,
  selected,
  createKind,
  onValue,
  onSign,
  onCreate,
  onSelect,
}: {
  doc: PDFDocumentProxy;
  page: number;
  width: number;
  mode: "fill" | "create";
  fields: Shown[];
  values: Record<string, Value>;
  stamps: Stamp[];
  selected: string | null;
  createKind: CreatableKind;
  onValue: (name: string, v: Value) => void;
  onSign: (f: Shown) => void;
  onCreate: (r: { page: number; x: number; y: number; width: number; height: number }) => void;
  onSelect: (key: string | null) => void;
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
    return { x: Math.max(0, Math.min(1, (e.clientX - (r?.left ?? 0)) / width)), y: Math.max(0, Math.min(1, (e.clientY - (r?.top ?? 0)) / height)) };
  };
  const box = (f: { x: number; y: number; width: number; height: number }): React.CSSProperties => ({ left: f.x * width, top: f.y * height, width: f.width * width, height: f.height * height });
  const mine = fields.filter((f) => f.page === page);
  const font = (f: Shown) => Math.max(8, Math.min(14, f.height * height * 0.62));

  return (
    <div
      ref={area}
      className={`absolute inset-0 ${mode === "create" ? "cursor-crosshair" : "pointer-events-none"}`}
      onPointerDown={(e) => {
        if (mode !== "create") return;
        const host = (e.target as HTMLElement).closest<HTMLElement>("[data-field]");
        if (host) {
          onSelect(host.dataset.field ?? null);
          return;
        }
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
        if (!draft) return;
        let w = Math.abs(draft.x1 - draft.x0);
        let h = Math.abs(draft.y1 - draft.y0);
        const small = createKind === "checkbox" || createKind === "radio";
        // Simple clic : taille par défaut (en points convertis).
        if (w * size.w < 4 && h * size.h < 4) {
          w = (small ? 12 : createKind === "signature" ? 180 : 160) / size.w;
          h = (small ? 12 : createKind === "signature" ? 50 : 18) / size.h;
        }
        onCreate({ page, x: Math.min(draft.x0, draft.x1), y: Math.min(draft.y0, draft.y1), width: w, height: h });
        setDraft(null);
      }}
    >
      {mine.map((f) => {
        const v = values[f.name];
        const common = "pointer-events-auto absolute rounded-[2px] border border-accent/50 bg-[#E8EEFF]/70 text-[#17181C] outline-none focus:border-accent focus:bg-white";
        if (mode === "create") {
          return (
            <div
              key={f.key}
              data-field={f.key}
              title={f.name}
              className={`absolute flex items-center overflow-hidden rounded-[2px] border px-1 text-[10px] ${selected === f.key ? "border-accent bg-accent/20" : f.created ? "border-accent/70 bg-accent/10" : "border-line-strong bg-sunken/50"}`}
              style={box(f)}
            >
              <span className="truncate text-accent-text">{f.name}</span>
            </div>
          );
        }
        if (f.kind === "checkbox" || f.kind === "radio") {
          const checked = f.kind === "checkbox" ? v === true : v === f.onValue;
          return (
            <input
              key={f.key}
              type={f.kind}
              aria-label={f.kind === "radio" ? `${f.name} : ${f.onValue ?? ""}` : f.name}
              name={f.kind === "radio" ? `lbp-${f.name}` : undefined}
              checked={checked}
              disabled={f.readonly}
              onChange={(e) => { onValue(f.name, f.kind === "checkbox" ? e.target.checked : (f.onValue ?? "")); }}
              className="pointer-events-auto absolute m-0 accent-[#2440C9]"
              style={box(f)}
            />
          );
        }
        if (f.kind === "combo" || f.kind === "list") {
          const multiple = f.kind === "list";
          return (
            <select
              key={f.key}
              aria-label={f.name}
              multiple={multiple}
              disabled={f.readonly}
              value={multiple ? (Array.isArray(v) ? v : typeof v === "string" ? [v] : []) : typeof v === "string" ? v : ""}
              onChange={(e) => { onValue(f.name, multiple ? [...e.target.selectedOptions].map((o) => o.value) : e.target.value); }}
              className={common}
              style={{ ...box(f), fontSize: font(f) }}
            >
              {!multiple && <option value="" />}
              {f.options.map((o) => (<option key={o} value={o}>{o}</option>))}
            </select>
          );
        }
        if (f.kind === "signature") {
          const s = stamps.find((x) => x.field === f.name);
          return (
            <button key={f.key} type="button" onClick={() => { onSign(f); }} className={`${common} flex items-center justify-center text-xs font-medium text-accent-text`} style={box(f)}>
              {s ? <img src={svgDataUrl(s.svg, s.color)} alt="" className="max-h-full max-w-full" /> : t("forms.sign_here")}
            </button>
          );
        }
        if (f.kind === "button") return null;
        const Tag = f.multiline ? "textarea" : "input";
        return (
          <Tag
            key={f.key}
            aria-label={f.name}
            value={typeof v === "string" ? v : ""}
            readOnly={f.readonly}
            onChange={(e: React.ChangeEvent<HTMLInputElement | HTMLTextAreaElement>) => { onValue(f.name, e.target.value); }}
            className={`${common} resize-none px-1`}
            style={{ ...box(f), fontSize: font(f) }}
          />
        );
      })}
      {draft && (
        <div aria-hidden="true" className="pointer-events-none absolute border border-dashed border-accent bg-accent/10" style={{ left: Math.min(draft.x0, draft.x1) * width, top: Math.min(draft.y0, draft.y1) * height, width: Math.abs(draft.x1 - draft.x0) * width, height: Math.abs(draft.y1 - draft.y0) * height }} />
      )}
    </div>
  );
}

export function FormsScreen({ path }: { path: string }) {
  const { t } = useTranslation();
  const go = useUi((s) => s.go);
  const vault = useVault();
  const addJob = useJobs((s) => s.add);
  const [pages, setPages] = useState(0);
  const [current, setCurrent] = useState(1);
  const [goTo, setGoTo] = useState<{ page: number; seq: number }>();
  const [mode, setMode] = useState<"fill" | "create">("fill");
  const [existing, setExisting] = useState<FieldInfo[] | null>(null);
  const [created, setCreated] = useState<Created[]>([]);
  const [values, setValues] = useState<Record<string, Value>>({});
  const [stamps, setStamps] = useState<Stamp[]>([]);
  const [flatten, setFlatten] = useState(false);
  const [createKind, setCreateKind] = useState<CreatableKind>("text");
  const [selected, setSelected] = useState<string | null>(null);
  const [signing, setSigning] = useState<Shown | null>(null);
  const [detecting, setDetecting] = useState(false);
  const [message, setMessage] = useState<string | null>(null);

  const input = useCallback(() => {
    const password = usePasswords.getState().get(path);
    return password !== undefined ? { path, password } : { path };
  }, [path]);
  const errorText = (e: unknown) => (isErrorPayload(e) ? t(`errors.${e.code}`, { defaultValue: e.message }) : String(e));

  useEffect(() => {
    void bridge.listFormFields(input()).then(
      (fields) => {
        setExisting(fields);
        if (fields.length === 0) setMode("create");
      },
      (e: unknown) => {
        setExisting([]);
        setMessage(errorText(e));
      },
    );
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [path]);

  const shown: Shown[] = [
    ...(existing ?? []).map((f, i) => ({ key: `e${i}`, name: f.name, kind: f.kind, page: f.page, x: f.x, y: f.y, width: f.width, height: f.height, options: f.options, onValue: f.on_value, readonly: f.readonly, multiline: f.multiline, created: false })),
    ...created.map((f) => ({
      key: f.id,
      name: f.name,
      kind: f.kind,
      page: f.page,
      x: f.x,
      y: f.y,
      width: f.width,
      height: f.height,
      options: f.options,
      onValue: f.kind === "radio" ? (f.options[0] ?? null) : f.kind === "checkbox" ? "Yes" : null,
      readonly: false,
      multiline: false,
      created: true,
    })),
  ];

  const names = new Set(shown.map((f) => f.name));
  const freshName = (base: string) => {
    let i = 1;
    while (names.has(`${base}_${i}`)) i += 1;
    return `${base}_${i}`;
  };

  const create = useCallback(
    (r: { page: number; x: number; y: number; width: number; height: number }, kind: CreatableKind = createKind, name?: string) => {
      const field: Created = {
        id: crypto.randomUUID(),
        kind: kind === "date" ? "text" : kind,
        date: kind === "date",
        name: name ?? freshName(t(`forms.base_${kind}`)),
        options: kind === "radio" ? [t("forms.choice", { n: 1 })] : kind === "combo" ? [t("forms.choice", { n: 1 }), t("forms.choice", { n: 2 })] : [],
        ...r,
      };
      setCreated((all) => [...all, field]);
      setSelected(field.id);
      return field;
    },
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [createKind, shown.length],
  );

  /** Traits → champs texte au-dessus ; petits carrés → cases à cocher. */
  const detect = async () => {
    setDetecting(true);
    setMessage(null);
    let added = 0;
    try {
      const doc = await getDocument(path);
      const taken = [...shown];
      const fresh: Created[] = [];
      for (let p = 1; p <= pages; p += 1) {
        const size = await pageSize(doc, p);
        const anchors = await bridge.detectAnchors(input(), p);
        for (const a of anchors) {
          let r: { page: number; x: number; y: number; width: number; height: number } | null = null;
          let kind: CreatableKind = "text";
          if (a.kind === "line" && a.width * size.w >= 40) {
            const h = 16 / size.h;
            r = { page: p, x: a.x, y: Math.max(0, a.y - h), width: a.width, height: h };
          } else if (a.kind === "square") {
            r = { page: p, x: a.x, y: a.y, width: a.width, height: a.height };
            kind = "checkbox";
          }
          if (!r) continue;
          const overlaps = taken.some((f) => f.page === p && f.x < r.x + r.width && r.x < f.x + f.width && f.y < r.y + r.height && r.y < f.y + f.height);
          if (overlaps) continue;
          const all = new Set([...names, ...fresh.map((f) => f.name)]);
          let i = 1;
          const base = t(`forms.base_${kind}`);
          while (all.has(`${base}_${i}`)) i += 1;
          const field: Created = { id: crypto.randomUUID(), kind: kind === "checkbox" ? "checkbox" : "text", date: false, name: `${base}_${i}`, options: [], ...r };
          fresh.push(field);
          taken.push({ key: field.id, name: field.name, kind: field.kind, ...r, options: [], onValue: null, readonly: false, multiline: false, created: true });
          added += 1;
        }
      }
      setCreated((all) => [...all, ...fresh]);
      setMessage(t("forms.detected", { count: added }));
    } catch (e) {
      setMessage(errorText(e));
    } finally {
      setDetecting(false);
    }
  };

  const stampWith = async (itemId: string) => {
    const f = signing;
    if (!f) return;
    setSigning(null);
    const svg = await vault.svg(itemId);
    const item = vault.items.find((m) => m.id === itemId);
    const doc = await getDocument(path);
    const size = await pageSize(doc, f.page);
    // Adapte le dessin au champ, proportions gardées, centré.
    const fw = f.width * size.w;
    const fh = f.height * size.h;
    const aspect = aspectOf(svg);
    const w = Math.min(fw, fh * aspect);
    const h = w / aspect;
    const stamp: Stamp = { field: f.name, page: f.page, x: f.x + (fw - w) / 2 / size.w, y: f.y + (fh - h) / 2 / size.h, width: w, height: h, svg, color: item?.attrs.ink ?? "#2440C9" };
    vault.markUsed(itemId);
    setStamps((all) => [...all.filter((s) => s.field !== f.name), stamp]);
  };

  const save = async () => {
    setMessage(null);
    const options = {
      values,
      create: created.map((f) => ({ kind: f.kind, name: f.name, page: f.page, x: f.x, y: f.y, width: f.width, height: f.height, options: f.options, date: f.date })),
      stamps: stamps.map((s) => ({ pages: { kind: "page", page: s.page }, x: s.x, y: s.y, width: s.width, height: s.height, rotation: 0, content: { type: "svg", svg: s.svg, color: s.color } })),
      flatten,
    };
    try {
      const id = await bridge.submitJob("forms", [input()], options, { suffix: flatten ? "_aplati" : "_rempli" });
      addJob(id, "forms", [path], true);
    } catch (e) {
      setMessage(errorText(e));
    }
  };

  const overlay = useCallback(
    ({ doc, page, width }: OverlayArgs) => (
      <FormsOverlay
        doc={doc}
        page={page}
        width={width}
        mode={mode}
        fields={shown}
        values={values}
        stamps={stamps}
        selected={selected}
        createKind={createKind}
        onValue={(name, v) => { setValues((all) => ({ ...all, [name]: v })); }}
        onSign={(f) => {
          void vault.refresh();
          setSigning(f);
        }}
        onCreate={(r) => { create(r); }}
        onSelect={setSelected}
      />
    ),
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [mode, existing, created, values, stamps, selected, createKind],
  );
  const onLoaded = useCallback((n: number) => {
    setPages(n);
  }, []);
  const onPageChange = useCallback((n: number) => {
    setCurrent(n);
  }, []);

  const sel = created.find((f) => f.id === selected) ?? null;
  const patchSel = (patch: Partial<Created>) => {
    if (sel) setCreated((all) => all.map((f) => (f.id === sel.id ? { ...f, ...patch } : f)));
  };
  const canSave = Object.keys(values).length > 0 || created.length > 0 || stamps.length > 0 || flatten;
  const locked = vault.status?.locked ?? false;

  return (
    <div className="flex min-w-0 flex-1 flex-col">
      <header className="flex h-14 shrink-0 items-center gap-3 border-b border-line bg-surface px-4">
        <button type="button" aria-label={t("nav.back")} onClick={() => { go({ name: "home" }); }} className="flex size-9 items-center justify-center rounded-lg hover:bg-sunken">
          <Icon d={ICONS.back} />
        </button>
        <div className="flex min-w-0 flex-col">
          <h1 className="truncate text-sm font-semibold" title={path}>{baseName(path)}</h1>
          <p className="text-xs text-subtle">{t("tools.forms.name")}{pages > 0 && ` · ${t("files.pages", { count: pages })}`}</p>
        </div>
        <div role="tablist" aria-label={t("forms.mode")} className="ml-4 grid grid-cols-2 gap-1 rounded-[10px] bg-sunken p-1 text-[13px]">
          {(["fill", "create"] as const).map((m) => (
            <button key={m} type="button" role="tab" aria-selected={mode === m} onClick={() => { setMode(m); }} className={`h-8 rounded-[7px] px-3 ${mode === m ? "bg-surface font-semibold shadow-card" : "text-muted hover:text-ink"}`}>
              {t(`forms.mode_${m}`)}
            </button>
          ))}
        </div>
        <button type="button" disabled={!canSave} onClick={() => void save()} className="ml-auto h-9 rounded-[10px] bg-accent px-4 text-[13px] font-semibold text-on-accent hover:bg-accent-hover disabled:opacity-40">
          {t("forms.save")}
        </button>
      </header>

      <div className="flex min-h-0 flex-1">
        <aside aria-label={t("viewer.pages")} className="w-[168px] shrink-0 border-r border-line bg-sidebar">
          {pages > 0 && <PageGrid path={path} pageCount={pages} thumbWidth={96} selected={current} onSelect={(p) => { setGoTo({ page: p, seq: Date.now() }); }} />}
        </aside>
        <section className="min-w-0 flex-1">
          <Viewer path={path} onLoaded={onLoaded} renderOverlay={overlay} onPageChange={onPageChange} {...(goTo ? { goTo } : {})} />
        </section>

        <aside aria-label={t("forms.panel")} className="flex w-[300px] shrink-0 flex-col gap-4 overflow-y-auto border-l border-line bg-surface p-[18px] text-[13px]">
          <p className="text-muted">
            {existing === null ? t("viewer.loading") : t("forms.summary", { count: existing.length, created: created.length })}
          </p>

          {mode === "fill" ? (
            <p className="rounded-[10px] bg-sunken p-3 text-xs leading-relaxed text-muted">{shown.length > 0 ? t("forms.fill_hint") : t("forms.no_fields")}</p>
          ) : (
            <>
              <section className="flex flex-col gap-2">
                <h2 className="text-sm font-semibold">{t("forms.new_field")}</h2>
                <div className="grid grid-cols-2 gap-1.5">
                  {CREATE_KINDS.map((k) => (
                    <button key={k} type="button" aria-pressed={createKind === k} onClick={() => { setCreateKind(k); }} className={`h-9 rounded-lg border px-2.5 text-left ${createKind === k ? "border-accent bg-accent-soft text-accent-text" : "border-line hover:border-line-strong"}`}>
                      {t(`forms.kind_${k}`)}
                    </button>
                  ))}
                </div>
                <p className="text-xs text-subtle">{t("forms.create_hint")}</p>
                <button type="button" disabled={detecting || pages === 0} onClick={() => void detect()} className="h-9 rounded-[10px] border border-line-strong font-medium hover:bg-sunken disabled:opacity-40">
                  {detecting ? "…" : t("forms.detect")}
                </button>
              </section>
              {sel && (
                <section aria-label={t("forms.selected")} className="animate-in flex flex-col gap-2.5 border-t border-line pt-4">
                  <div className="flex items-center">
                    <h2 className="text-sm font-semibold">{t(`forms.kind_${sel.date ? "date" : sel.kind}`)}</h2>
                    <button type="button" onClick={() => { setCreated((all) => all.filter((f) => f.id !== sel.id)); setSelected(null); }} className="ml-auto text-danger hover:underline">{t("vault.delete")}</button>
                  </div>
                  <label className="flex flex-col gap-1">
                    <span className="text-muted">{t("forms.name")}</span>
                    <input value={sel.name} maxLength={80} onChange={(e) => { patchSel({ name: e.target.value.replace(/\./g, "_") }); }} className="h-9 rounded-lg border border-line-strong bg-surface px-2.5 outline-none focus:border-accent" />
                    {sel.kind === "radio" && <span className="text-xs text-subtle">{t("forms.radio_hint")}</span>}
                  </label>
                  {(sel.kind === "combo" || sel.kind === "radio") && (
                    <label className="flex flex-col gap-1">
                      <span className="text-muted">{sel.kind === "radio" ? t("forms.radio_value") : t("forms.choices")}</span>
                      <input
                        defaultValue={sel.options.join(", ")}
                        key={sel.id}
                        onBlur={(e) => { patchSel({ options: e.target.value.split(",").map((s) => s.trim()).filter(Boolean).slice(0, sel.kind === "radio" ? 1 : 200) }); }}
                        className="h-9 rounded-lg border border-line-strong bg-surface px-2.5 outline-none focus:border-accent"
                      />
                    </label>
                  )}
                </section>
              )}
            </>
          )}

          <label className="flex items-start gap-2 border-t border-line pt-4">
            <input type="checkbox" checked={flatten} onChange={(e) => { setFlatten(e.target.checked); }} className="mt-0.5 size-4" />
            <span>{t("forms.flatten")}<span className="block text-xs text-muted">{t("forms.flatten_hint")}</span></span>
          </label>

          {message && <p role="status" className="text-xs text-muted">{message}</p>}
          <JobQueue toolId="forms" />
        </aside>
      </div>

      <Modal open={signing !== null} onClose={() => { setSigning(null); }} title={t("forms.choose_signature")}>
        {locked ? (
          <LockPanel compact />
        ) : (
          <div className="grid grid-cols-3 gap-2.5">
            {vault.items.filter((m) => m.kind !== "certificate").map((item) => (
              <button key={item.id} type="button" onClick={() => void stampWith(item.id)} title={item.name} className="flex h-[72px] items-center justify-center rounded-[10px] border border-line bg-white px-2 hover:border-accent">
                <SignatureThumb id={item.id} color={item.attrs.ink ?? "#2440C9"} className="max-h-12 max-w-full" />
              </button>
            ))}
            {vault.items.length === 0 && <p className="col-span-3 text-sm text-muted">{t("forms.no_signature")}</p>}
          </div>
        )}
      </Modal>
    </div>
  );
}
