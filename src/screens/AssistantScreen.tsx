/**
 * Écran « Assistant IA » (J10) : améliorer, corriger, reformuler, rédiger,
 * résumer ou traduire du texte d'un PDF, avec le modèle local (Ollama) ou
 * un service en ligne activé par l'utilisateur.
 *
 * Rien ne part sans confirmation : pour un service en ligne, l'aperçu
 * montre le domaine, le modèle et le texte exact avant l'envoi. La
 * réponse est une proposition, appliquée au PDF seulement sur demande.
 */
import { useEffect, useMemo, useState } from "react";
import { useTranslation } from "react-i18next";

import { Icon, ICONS } from "@/components/Icon";
import { JobQueue } from "@/components/JobQueue";
import { Modal } from "@/components/Modal";
import { bridge, isErrorPayload, type AiPreview, type AiProvider, type AiRequest, type AiTask, type TextBlock } from "@/lib/bridge";
import { useJobs } from "@/stores/jobs";
import { usePasswords } from "@/stores/passwords";
import { baseName, useUi } from "@/stores/ui";

const TASKS: AiTask[] = ["improve", "correct", "rewrite", "draft", "summarize", "translate"];
/** Tâches dont le résultat remplace les blocs, un paragraphe par bloc. */
const IN_PLACE: AiTask[] = ["improve", "correct", "rewrite", "translate"];
const LANGUAGES = ["", "français", "English", "español", "Deutsch", "italiano", "português", "Nederlands", "中文", "日本語", "العربية"];

export function AssistantScreen({ path }: { path: string | null }) {
  const { t } = useTranslation();
  const go = useUi((s) => s.go);
  const prefs = useUi((s) => s.prefs);
  const addJob = useJobs((s) => s.add);
  const [blocks, setBlocks] = useState<TextBlock[] | null>(null);
  const [picked, setPicked] = useState<Set<number>>(new Set());
  const [free, setFree] = useState("");
  const [task, setTask] = useState<AiTask>("improve");
  const [instructions, setInstructions] = useState("");
  const [language, setLanguage] = useState("");
  const [providers, setProviders] = useState<AiProvider[]>([]);
  const [localModels, setLocalModels] = useState<string[]>([]);
  const [choice, setChoice] = useState("");
  const [preview, setPreview] = useState<AiPreview | null>(null);
  const [busy, setBusy] = useState(false);
  const [result, setResult] = useState("");
  const [message, setMessage] = useState<{ ok: boolean; text: string } | null>(null);

  const input = () => {
    const password = path ? usePasswords.getState().get(path) : undefined;
    return password !== undefined ? { path: path ?? "", password } : { path: path ?? "" };
  };
  const errorText = (e: unknown) => (isErrorPayload(e) ? t(`errors.${e.code}`, { defaultValue: e.message }) : String(e));

  useEffect(() => {
    if (path) void bridge.pageBlocks(input()).then(setBlocks, (e: unknown) => { setMessage({ ok: false, text: errorText(e) }); });
    void bridge.aiProviders().then((list) => {
      const usable = list.filter((p) => p.enabled && p.has_key);
      setProviders(usable);
      setChoice((c) => c || (usable[0] ? `cloud:${usable[0].id}` : ""));
    });
    // Modèle local proposé en premier, s'il est activé et présent.
    if (prefs.intelligence) {
      void bridge.llmModels().then((models) => {
        const names = models.map((m) => m.name);
        setLocalModels(names);
        if (names[0]) setChoice(`local:${names[0]}`);
      }, () => undefined);
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [path]);

  const selected = useMemo(() => (blocks ?? []).filter((_, i) => picked.has(i)), [blocks, picked]);
  const text = selected.length > 0 ? selected.map((b) => b.text).join("\n\n") : free;
  const request = (): AiRequest => ({ provider: choice.startsWith("cloud:") ? (choice.slice(6) as AiRequest["provider"]) : "custom", task, instructions, language, text });

  const prepare = async () => {
    setMessage(null);
    if (choice.startsWith("local:")) {
      await run(true);
      return;
    }
    try {
      setPreview(await bridge.aiPreview(request()));
    } catch (e) {
      setMessage({ ok: false, text: errorText(e) });
    }
  };

  const run = async (local: boolean) => {
    setPreview(null);
    setBusy(true);
    try {
      setResult(local ? await bridge.aiRunLocal(choice.slice(6), request()) : await bridge.aiRun(request()));
    } catch (e) {
      setMessage({ ok: false, text: errorText(e) });
    } finally {
      setBusy(false);
    }
  };

  const paragraphs = result.split(/\n\s*\n/).map((p) => p.trim()).filter(Boolean);
  const canApply = path !== null && selected.length > 0 && IN_PLACE.includes(task) && paragraphs.length === selected.length;

  const apply = async () => {
    const edits = selected.map((b, i) => ({ page: b.page, rect: b.rect, size: b.size, heading: b.heading, text: paragraphs[i] ?? b.text }));
    try {
      const id = await bridge.submitJob("rewrite", [input()], { edits }, { suffix: "_revu" });
      addJob(id, "rewrite", [path ?? ""], true);
    } catch (e) {
      setMessage({ ok: false, text: errorText(e) });
    }
  };

  const saveAs = async () => {
    const dest = await bridge.pickSavePath(`${path ? baseName(path).replace(/\.pdf$/i, "") : "texte"}-${task}.txt`, "txt");
    if (!dest) return;
    try {
      await bridge.saveText(dest, result);
      setMessage({ ok: true, text: t("assistant.saved", { name: baseName(dest) }) });
    } catch (e) {
      setMessage({ ok: false, text: errorText(e) });
    }
  };

  const pickPdf = async () => {
    const [f] = await bridge.pickFiles(["pdf"], false);
    if (f) go({ name: "assistant", path: f });
  };

  const toggle = (i: number) => {
    setPicked((s) => {
      const n = new Set(s);
      if (n.has(i)) n.delete(i);
      else n.add(i);
      return n;
    });
  };

  const noProvider = providers.length === 0 && localModels.length === 0;

  return (
    <div className="flex min-w-0 flex-1 flex-col">
      <header className="flex h-14 shrink-0 items-center gap-3 border-b border-line bg-surface px-4">
        <button type="button" aria-label={t("nav.back")} onClick={() => { go({ name: "home" }); }} className="flex size-9 items-center justify-center rounded-lg hover:bg-sunken">
          <Icon d={ICONS.back} />
        </button>
        <div className="flex min-w-0 flex-col">
          <h1 className="text-sm font-semibold">{t("tools.assistant.name")}</h1>
          <p className="truncate text-xs text-subtle">{path ? baseName(path) : t("assistant.no_pdf")}</p>
        </div>
        <button type="button" onClick={() => void pickPdf()} className="ml-auto h-9 rounded-[10px] border border-line-strong px-3 text-[13px] font-medium hover:bg-sunken">{t("assistant.open_pdf")}</button>
      </header>

      <div className="flex min-h-0 flex-1">
        <aside aria-label={t("assistant.source")} className="flex w-[340px] shrink-0 flex-col gap-2 overflow-y-auto border-r border-line bg-sidebar p-3 text-[13px]">
          <h2 className="px-1 text-sm font-semibold">{t("assistant.source")}</h2>
          {blocks === null ? (
            <textarea value={free} onChange={(e) => { setFree(e.target.value); }} rows={14} placeholder={t("assistant.free_placeholder")} className="rounded-lg border border-line-strong bg-surface p-2 outline-none focus:border-accent" />
          ) : (
            <>
              <p className="px-1 text-xs text-muted">{t("assistant.pick_blocks", { count: picked.size })}</p>
              <ul className="flex flex-col gap-1">
                {blocks.map((b, i) => (
                  <li key={i}>
                    <label className={`flex cursor-pointer gap-2 rounded-lg border p-2 ${picked.has(i) ? "border-accent bg-accent-soft" : "border-line bg-surface hover:border-line-strong"}`}>
                      <input type="checkbox" checked={picked.has(i)} onChange={() => { toggle(i); }} className="mt-0.5 size-4 shrink-0" />
                      <span className="min-w-0">
                        <span className="text-[11px] text-subtle">p. {b.page}{b.heading ? ` · ${t("assistant.heading")}` : ""}</span>
                        <span className={`line-clamp-3 block ${b.heading ? "font-semibold" : ""}`}>{b.text}</span>
                      </span>
                    </label>
                  </li>
                ))}
              </ul>
            </>
          )}
        </aside>

        <main className="flex min-w-0 flex-1 flex-col gap-4 overflow-y-auto p-6 text-[13px]">
          <div role="radiogroup" aria-label={t("assistant.task")} className="flex flex-wrap gap-1.5">
            {TASKS.map((k) => (
              <button key={k} type="button" role="radio" aria-checked={task === k} onClick={() => { setTask(k); }} className={`h-9 rounded-lg border px-3 ${task === k ? "border-accent bg-accent-soft font-semibold text-accent-text" : "border-line-strong hover:bg-sunken"}`}>
                {t(`assistant.task_${k}`)}
              </button>
            ))}
          </div>
          <textarea value={instructions} onChange={(e) => { setInstructions(e.target.value); }} rows={2} maxLength={2000} placeholder={t(`assistant.instructions_${task}`)} className="rounded-lg border border-line-strong bg-surface p-2 outline-none focus:border-accent" />
          <div className="flex flex-wrap items-center gap-3">
            <label className="flex items-center gap-2">
              <span className="text-muted">{task === "translate" ? t("ai.target") : t("assistant.language")}</span>
              <select value={language} onChange={(e) => { setLanguage(e.target.value); }} className="h-9 rounded-lg border border-line-strong bg-surface px-2">
                {LANGUAGES.map((l) => <option key={l} value={l}>{l || t("ai.same_language")}</option>)}
              </select>
            </label>
            <label className="flex items-center gap-2">
              <span className="text-muted">{t("assistant.model")}</span>
              <select value={choice} onChange={(e) => { setChoice(e.target.value); }} className="h-9 max-w-[320px] rounded-lg border border-line-strong bg-surface px-2">
                {localModels.map((m) => <option key={m} value={`local:${m}`}>{t("assistant.local", { model: m })}</option>)}
                {providers.map((p) => <option key={p.id} value={`cloud:${p.id}`}>{`${p.name} · ${p.model}`}</option>)}
              </select>
            </label>
            <button type="button" disabled={busy || noProvider || !choice || text.trim() === "" || (task === "translate" && !language)} onClick={() => void prepare()} className="ml-auto h-10 rounded-[10px] bg-accent px-5 font-semibold text-on-accent hover:bg-accent-hover disabled:opacity-40">
              {busy ? "…" : choice.startsWith("local:") ? t("assistant.run_local") : t("assistant.prepare")}
            </button>
          </div>
          {noProvider && <p className="rounded-lg bg-sunken p-3 text-xs text-muted">{t("assistant.no_provider")}</p>}

          <section className="flex min-h-0 flex-1 flex-col gap-2">
            <h2 className="text-sm font-semibold">{t("assistant.result")}</h2>
            <textarea value={result} onChange={(e) => { setResult(e.target.value); }} placeholder={t("assistant.result_placeholder")} className="min-h-[220px] flex-1 rounded-lg border border-line-strong bg-surface p-3 leading-relaxed outline-none focus:border-accent" />
            <div className="flex flex-wrap items-center gap-2">
              <button type="button" disabled={!result} onClick={() => void navigator.clipboard.writeText(result)} className="h-9 rounded-lg border border-line-strong px-3 hover:bg-sunken disabled:opacity-40">{t("assistant.copy")}</button>
              <button type="button" disabled={!result} onClick={() => void saveAs()} className="h-9 rounded-lg border border-line-strong px-3 hover:bg-sunken disabled:opacity-40">{t("assistant.save_txt")}</button>
              <button type="button" disabled={!canApply} onClick={() => void apply()} className="h-9 rounded-lg bg-accent px-3 font-semibold text-on-accent hover:bg-accent-hover disabled:opacity-40">{t("assistant.apply")}</button>
              {result && selected.length > 0 && IN_PLACE.includes(task) && !canApply && <span className="text-xs text-warning">{t("assistant.mismatch", { got: paragraphs.length, want: selected.length })}</span>}
            </div>
            <p className="text-xs text-subtle">{t("assistant.review_note")}</p>
          </section>
          {message && <p role="status" className={`text-xs ${message.ok ? "text-success" : "text-danger"}`}>{message.text}</p>}
          <JobQueue toolId="rewrite" />
        </main>
      </div>

      <Modal open={preview !== null} onClose={() => { setPreview(null); }} title={t("assistant.confirm_title")} width={620}>
        {preview && (
          <div className="flex flex-col gap-3 text-[13px]">
            <p className="rounded-lg bg-warning-soft p-3 text-warning">{t("assistant.confirm_body", { provider: preview.provider, host: preview.host, model: preview.model, count: preview.characters })}</p>
            <details>
              <summary className="cursor-pointer text-muted">{t("assistant.system_prompt")}</summary>
              <pre className="mt-1 whitespace-pre-wrap rounded bg-sunken p-2 text-xs" data-selectable>{preview.system}</pre>
            </details>
            <pre className="max-h-72 overflow-y-auto whitespace-pre-wrap rounded-lg border border-line bg-surface p-3 text-xs" data-selectable>{preview.user}</pre>
            <div className="flex justify-end gap-2">
              <button type="button" onClick={() => { setPreview(null); }} className="h-9 rounded-lg px-3 hover:bg-sunken">{t("assistant.cancel")}</button>
              <button type="button" onClick={() => void run(false)} className="h-9 rounded-lg bg-accent px-4 font-semibold text-on-accent hover:bg-accent-hover">{t("assistant.send", { host: preview.host })}</button>
            </div>
          </div>
        )}
      </Modal>
    </div>
  );
}
