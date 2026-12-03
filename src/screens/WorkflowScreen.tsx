/**
 * Écran « Flux de travail » : flux nommés (enchaînements d'outils),
 * édition des étapes avec les réglages de chaque outil, exécution sur des
 * fichiers ou sur un dossier surveillé, import et export JSON.
 */
import { useCallback, useEffect, useMemo, useState } from "react";
import { useTranslation } from "react-i18next";

import { Dropzone, useFileDrop } from "@/components/Dropzone";
import { Icon, ICONS } from "@/components/Icon";
import { JobQueue } from "@/components/JobQueue";
import { LockPanel } from "@/components/signature/LockPanel";
import { SignatureThumb } from "@/components/signature/SignatureThumb";
import { bridge, isErrorPayload, type SavedWorkflow, type WorkflowStep, type WatchEvent } from "@/lib/bridge";
import { aspectOf } from "@/lib/signature/svg";
import { useJobs } from "@/stores/jobs";
import { baseName, useUi } from "@/stores/ui";
import { useVault } from "@/stores/vault";
import { CATALOG, isAvailable } from "@/tools/catalog";
import { PDF_OR_IMAGES, TOOL_UI } from "@/tools/registry";

/** Outils utilisables comme étape (réglages dans le registre, ou Signer). */
function stepTools(first: boolean): string[] {
  const ids = CATALOG.map((c) => c.id).filter((id) => isAvailable(id) && (TOOL_UI[id] !== undefined || id === "sign"));
  return first ? ids : ids.filter((id) => (TOOL_UI[id]?.accepts ?? ["pdf"]).includes("pdf"));
}

interface SignStepValue {
  item: string;
  color: string;
  corner: "bottom_right" | "bottom_left" | "top_right";
  pages: "last" | "first" | "all";
  width: number;
  aspect: number;
}

const SIGN_DEFAULTS: SignStepValue = { item: "", color: "#2440C9", corner: "bottom_right", pages: "last", width: 150, aspect: 3 };

/** Options de l'outil `sign` à partir des réglages simplifiés de l'étape. */
function signOptions(v: SignStepValue) {
  const height = v.width / Math.max(0.2, v.aspect);
  // Marges de 8 % ; la page fait au moins ~ 600 points de large.
  const x = v.corner === "bottom_left" ? 0.08 : 1 - 0.08 - v.width / 595;
  const y = v.corner === "top_right" ? 0.08 : 1 - 0.1 - height / 842;
  const pages = v.pages === "all" ? { kind: "all", exclude: [] } : { kind: v.pages };
  return {
    incremental: false,
    placements: [{ pages, x, y, width: v.width, height, rotation: 0, content: { type: "vault", item: v.item, color: v.color } }],
    // Réglages d'origine, pour rouvrir l'étape dans l'éditeur.
    ui: v,
  };
}

function SignStep({ value, onChange }: { value: SignStepValue; onChange: (v: SignStepValue) => void }) {
  const { t } = useTranslation();
  const vault = useVault();
  useEffect(() => {
    void vault.refresh();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);
  if (vault.status?.locked) return <LockPanel compact />;
  const items = vault.items.filter((m) => m.kind !== "certificate");
  return (
    <div className="flex flex-col gap-3 text-[13px]">
      <div className="grid grid-cols-3 gap-2">
        {items.map((m) => (
          <button
            key={m.id}
            type="button"
            aria-pressed={value.item === m.id}
            onClick={() => {
              void vault.svg(m.id).then((svg) => { onChange({ ...value, item: m.id, color: m.attrs.ink ?? value.color, aspect: aspectOf(svg) }); });
            }}
            className={`flex h-14 items-center justify-center rounded-lg border bg-white px-2 ${value.item === m.id ? "border-accent" : "border-line hover:border-line-strong"}`}
          >
            <SignatureThumb id={m.id} color={m.attrs.ink ?? value.color} className="max-h-10 max-w-full" />
          </button>
        ))}
      </div>
      {items.length === 0 && <p className="text-muted">{t("forms.no_signature")}</p>}
      <div className="flex flex-wrap gap-2">
        <select aria-label={t("workflows.sign_pages")} value={value.pages} onChange={(e) => { onChange({ ...value, pages: e.target.value as SignStepValue["pages"] }); }} className="h-9 rounded-lg border border-line-strong bg-surface px-2">
          {(["last", "first", "all"] as const).map((p) => <option key={p} value={p}>{t(`workflows.pages_${p}`)}</option>)}
        </select>
        <select aria-label={t("workflows.sign_corner")} value={value.corner} onChange={(e) => { onChange({ ...value, corner: e.target.value as SignStepValue["corner"] }); }} className="h-9 rounded-lg border border-line-strong bg-surface px-2">
          {(["bottom_right", "bottom_left", "top_right"] as const).map((c) => <option key={c} value={c}>{t(`workflows.corner_${c}`)}</option>)}
        </select>
      </div>
      <p className="text-xs text-subtle">{t("workflows.sign_note")}</p>
    </div>
  );
}

function StepEditor({ step, index, count, onChange, onMove, onRemove }: { step: WorkflowStep; index: number; count: number; onChange: (s: WorkflowStep) => void; onMove: (d: -1 | 1) => void; onRemove: () => void }) {
  const { t } = useTranslation();
  const [open, setOpen] = useState(true);
  const ui = TOOL_UI[step.tool];
  return (
    <li className="rounded-xl border border-line bg-surface">
      <div className="flex items-center gap-2 px-3 py-2.5">
        <span className="flex size-6 items-center justify-center rounded-full bg-accent-soft text-xs font-semibold text-accent-text">{index + 1}</span>
        <button type="button" onClick={() => { setOpen((o) => !o); }} aria-expanded={open} className="flex-1 text-left text-sm font-semibold">
          {t(`tools.${step.tool}.name`)}
        </button>
        <button type="button" aria-label={t("workflows.up")} disabled={index === 0} onClick={() => { onMove(-1); }} className="flex size-8 items-center justify-center rounded-lg hover:bg-sunken disabled:opacity-30"><Icon d="M6 15l6-6 6 6" size={15} /></button>
        <button type="button" aria-label={t("workflows.down")} disabled={index === count - 1} onClick={() => { onMove(1); }} className="flex size-8 items-center justify-center rounded-lg hover:bg-sunken disabled:opacity-30"><Icon d="M6 9l6 6 6-6" size={15} /></button>
        <button type="button" aria-label={t("vault.delete")} onClick={onRemove} className="flex size-8 items-center justify-center rounded-lg text-danger hover:bg-sunken"><Icon d={ICONS.close} size={15} /></button>
      </div>
      {open && (
        <div className="border-t border-line p-4">
          {step.tool === "sign" ? (
            <SignStep
              value={{ ...SIGN_DEFAULTS, ...((step.options as { ui?: SignStepValue }).ui ?? {}) }}
              onChange={(v) => { onChange({ ...step, options: signOptions(v) }); }}
            />
          ) : ui ? (
            <ui.Options value={step.options} onChange={(v: unknown) => { onChange({ ...step, options: v }); }} files={[]} />
          ) : null}
        </div>
      )}
    </li>
  );
}

const EMPTY = { name: "", steps: [] as WorkflowStep[] };

export function WorkflowScreen() {
  const { t } = useTranslation();
  const go = useUi((s) => s.go);
  const addJob = useJobs((s) => s.add);
  const [flows, setFlows] = useState<SavedWorkflow[]>([]);
  const [currentId, setCurrentId] = useState<string | null>(null);
  const [draft, setDraft] = useState(EMPTY);
  const [dirty, setDirty] = useState(false);
  const [adding, setAdding] = useState("");
  const [files, setFiles] = useState<string[]>([]);
  const [watching, setWatching] = useState<string[]>([]);
  const [watchLog, setWatchLog] = useState<WatchEvent[]>([]);
  const [message, setMessage] = useState<{ ok: boolean; text: string } | null>(null);

  const errorText = (e: unknown) => (isErrorPayload(e) ? t(`errors.${e.code}`, { defaultValue: e.message }) : String(e));

  const reload = useCallback(async () => {
    setFlows(await bridge.workflowList());
    setWatching(await bridge.workflowWatching());
  }, []);

  useEffect(() => {
    void bridge.workflowList().then(setFlows);
    void bridge.workflowWatching().then(setWatching);
    const un = bridge.onWatchEvent((e) => { setWatchLog((l) => [e, ...l].slice(0, 50)); });
    return () => {
      void un.then((f) => { f(); });
    };
  }, []);

  const open = (f: SavedWorkflow | null) => {
    setCurrentId(f?.id ?? null);
    setDraft(f ? { name: f.name, steps: f.steps } : EMPTY);
    setDirty(false);
    setMessage(null);
  };

  const patch = (next: Partial<typeof draft>) => {
    setDraft((d) => ({ ...d, ...next }));
    setDirty(true);
  };

  const available = useMemo(() => stepTools(draft.steps.length === 0), [draft.steps.length]);

  const addStep = (tool: string) => {
    if (!tool) return;
    const options = tool === "sign" ? signOptions(SIGN_DEFAULTS) : (TOOL_UI[tool]?.defaults ?? {});
    patch({ steps: [...draft.steps, { tool, options }] });
    setAdding("");
  };

  const save = async () => {
    try {
      const saved = await bridge.workflowSave(currentId, draft);
      setCurrentId(saved.id);
      setDirty(false);
      setMessage({ ok: true, text: t("workflows.saved") });
      await reload();
    } catch (e) {
      setMessage({ ok: false, text: errorText(e) });
    }
  };

  const remove = async () => {
    if (!currentId) return;
    await bridge.workflowDelete(currentId);
    open(null);
    await reload();
  };

  const importFlow = async () => {
    const [path] = await bridge.pickFiles(["json"], false);
    if (!path) return;
    try {
      const saved = await bridge.workflowImport(path);
      await reload();
      open(saved);
    } catch (e) {
      setMessage({ ok: false, text: errorText(e) });
    }
  };

  const exportFlow = async () => {
    if (!currentId) return;
    const path = await bridge.pickSavePath(`${draft.name || "flux"}.json`, "json");
    if (!path) return;
    try {
      await bridge.workflowExport(currentId, path);
      setMessage({ ok: true, text: t("workflows.exported", { name: baseName(path) }) });
    } catch (e) {
      setMessage({ ok: false, text: errorText(e) });
    }
  };

  // Les fichiers d'entrée sont ceux de la première étape (Signer accepte aussi les images).
  const firstTool = draft.steps[0]?.tool;
  const inputs = firstTool === "sign" ? PDF_OR_IMAGES : (firstTool && TOOL_UI[firstTool]?.accepts) || ["pdf"];
  const { hovering, rejected, choose } = useFileDrop(inputs, (paths) => { setFiles((f) => [...new Set([...f, ...paths])]); });

  const run = async () => {
    setMessage(null);
    try {
      const id = await bridge.submitJob("workflow", files.map((path) => ({ path })), draft, { suffix: "_traite" });
      addJob(id, "workflow", files, true);
    } catch (e) {
      setMessage({ ok: false, text: errorText(e) });
    }
  };

  const watch = async () => {
    if (!currentId) return;
    if (watching.includes(currentId)) {
      await bridge.workflowWatchStop(currentId);
      await reload();
      return;
    }
    const folder = await bridge.pickFolder();
    if (!folder) return;
    try {
      const out = await bridge.workflowWatchStart(currentId, folder);
      setMessage({ ok: true, text: t("workflows.watch_started", { folder: baseName(folder), out: baseName(out) }) });
      await reload();
    } catch (e) {
      setMessage({ ok: false, text: errorText(e) });
    }
  };

  const valid = draft.name.trim() !== "" && draft.steps.length > 0;
  const isWatching = currentId !== null && watching.includes(currentId);

  return (
    <div className="flex min-w-0 flex-1 flex-col">
      <header className="flex h-14 shrink-0 items-center gap-3 border-b border-line bg-surface px-4">
        <button type="button" aria-label={t("nav.back")} onClick={() => { go({ name: "home" }); }} className="flex size-9 items-center justify-center rounded-lg hover:bg-sunken">
          <Icon d={ICONS.back} />
        </button>
        <h1 className="text-sm font-semibold">{t("tools.workflows.name")}</h1>
        <button type="button" onClick={() => void importFlow()} className="ml-auto h-9 rounded-[10px] border border-line-strong px-3 text-[13px] font-medium hover:bg-sunken">{t("workflows.import")}</button>
      </header>

      <div className="flex min-h-0 flex-1">
        <aside aria-label={t("workflows.list")} className="flex w-[232px] shrink-0 flex-col gap-1 overflow-y-auto border-r border-line bg-sidebar p-3">
          <button type="button" onClick={() => { open(null); }} className="mb-2 h-10 rounded-[10px] border border-dashed border-line-strong text-[13px] text-muted hover:border-accent hover:text-ink">+ {t("workflows.new")}</button>
          {flows.map((f) => (
            <button key={f.id} type="button" aria-current={currentId === f.id} onClick={() => { open(f); }} className={`flex items-center gap-2 rounded-lg px-2.5 py-2 text-left text-sm ${currentId === f.id ? "bg-surface font-semibold shadow-card" : "hover:bg-sunken"}`}>
              <span className="truncate">{f.name}</span>
              {watching.includes(f.id) && <span title={t("workflows.watching")} className="ml-auto size-2 shrink-0 rounded-full bg-success" />}
              <span className="ml-auto text-xs text-subtle">{f.steps.length}</span>
            </button>
          ))}
          {flows.length === 0 && <p className="px-2 text-xs text-subtle">{t("workflows.none")}</p>}
        </aside>

        <main className="flex min-w-0 flex-1 flex-col gap-4 overflow-y-auto p-6">
          <input
            value={draft.name}
            maxLength={80}
            placeholder={t("workflows.name_placeholder")}
            aria-label={t("workflows.name")}
            onChange={(e) => { patch({ name: e.target.value }); }}
            className="h-11 rounded-[10px] border border-line-strong bg-surface px-3 text-lg font-semibold outline-none focus:border-accent"
          />
          <ol className="flex flex-col gap-3">
            {draft.steps.map((s, i) => (
              <StepEditor
                key={`${i}-${s.tool}`}
                step={s}
                index={i}
                count={draft.steps.length}
                onChange={(next) => { patch({ steps: draft.steps.map((x, k) => (k === i ? next : x)) }); }}
                onMove={(d) => {
                  const steps = [...draft.steps];
                  const [it] = steps.splice(i, 1);
                  if (it) steps.splice(i + d, 0, it);
                  patch({ steps });
                }}
                onRemove={() => { patch({ steps: draft.steps.filter((_, k) => k !== i) }); }}
              />
            ))}
          </ol>
          <label className="flex items-center gap-2 text-[13px]">
            <span className="text-muted">{t("workflows.add_step")}</span>
            <select value={adding} onChange={(e) => { addStep(e.target.value); }} className="h-9 rounded-lg border border-line-strong bg-surface px-2">
              <option value="">{t("workflows.choose_tool")}</option>
              {available.map((id) => <option key={id} value={id}>{t(`tools.${id}.name`)}</option>)}
            </select>
          </label>
          {draft.steps.length === 0 && <p className="rounded-[10px] bg-sunken p-4 text-[13px] text-muted">{t("workflows.hint")}</p>}
        </main>

        <aside aria-label={t("workflows.run")} className="flex w-[300px] shrink-0 flex-col gap-4 overflow-y-auto border-l border-line bg-surface p-[18px] text-[13px]">
          <div className="flex gap-2">
            <button type="button" disabled={!valid || !dirty} onClick={() => void save()} className="h-9 flex-1 rounded-[10px] bg-accent font-semibold text-on-accent hover:bg-accent-hover disabled:opacity-40">{t("workflows.save")}</button>
            <button type="button" disabled={!currentId} onClick={() => void exportFlow()} className="h-9 rounded-[10px] border border-line-strong px-3 hover:bg-sunken disabled:opacity-40">{t("workflows.export")}</button>
            <button type="button" disabled={!currentId} onClick={() => void remove()} aria-label={t("vault.delete")} className="flex size-9 items-center justify-center rounded-[10px] text-danger hover:bg-sunken disabled:opacity-40"><Icon d={ICONS.close} size={16} /></button>
          </div>

          <section className="flex flex-col gap-2 border-t border-line pt-4">
            <h2 className="text-sm font-semibold">{t("workflows.run_on_files")}</h2>
            <Dropzone accepts={inputs} hovering={hovering} rejected={rejected} onChoose={() => void choose()} compact />
            {files.length > 0 && (
              <ul className="flex flex-col gap-0.5">
                {files.map((f) => (
                  <li key={f} className="flex items-center gap-2">
                    <span className="truncate" title={f}>{baseName(f)}</span>
                    <button type="button" aria-label={t("vault.delete")} onClick={() => { setFiles((all) => all.filter((x) => x !== f)); }} className="ml-auto text-subtle hover:text-danger"><Icon d={ICONS.close} size={13} /></button>
                  </li>
                ))}
              </ul>
            )}
            <button type="button" disabled={!valid || files.length === 0} onClick={() => void run()} className="h-9 rounded-[10px] bg-accent font-semibold text-on-accent hover:bg-accent-hover disabled:opacity-40">{t("workflows.run_button", { count: files.length })}</button>
          </section>

          <section className="flex flex-col gap-2 border-t border-line pt-4">
            <h2 className="text-sm font-semibold">{t("workflows.watch")}</h2>
            <p className="text-xs text-muted">{t("workflows.watch_hint")}</p>
            <button type="button" disabled={!currentId || dirty} onClick={() => void watch()} className={`h-9 rounded-[10px] border font-medium disabled:opacity-40 ${isWatching ? "border-danger text-danger" : "border-line-strong hover:bg-sunken"}`}>
              {isWatching ? t("workflows.watch_stop") : t("workflows.watch_start")}
            </button>
            {watchLog.length > 0 && (
              <ul className="flex max-h-40 flex-col gap-1 overflow-y-auto text-xs">
                {watchLog.map((e, i) => (
                  <li key={i} className={e.type === "failed" ? "text-danger" : "text-success"}>
                    {e.type === "failed" ? "✗" : "✓"} {baseName(e.file)}{e.type === "failed" ? ` : ${e.message}` : ""}
                  </li>
                ))}
              </ul>
            )}
          </section>

          {message && <p role="status" className={`text-xs ${message.ok ? "text-success" : "text-danger"}`}>{message.text}</p>}
          <JobQueue toolId="workflow" />
        </aside>
      </div>
    </div>
  );
}
