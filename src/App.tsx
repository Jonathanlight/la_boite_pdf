/**
 * Écran de diagnostic du jalon J0 : il vérifie le pont Rust ↔ interface
 * (outils, composants, file de tâches, lecture par plages dans pdf.js).
 * Il sera remplacé par l'interface définitive une fois les maquettes
 * validées.
 */
import { open } from "@tauri-apps/plugin-dialog";
import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";

import { bridge, isErrorPayload, type SidecarStatus, type ToolInfo } from "@/lib/bridge";
import { openPdf } from "@/lib/pdf";
import { useJobs } from "@/stores/jobs";

export function App() {
  const { t } = useTranslation();
  const [tools, setTools] = useState<ToolInfo[]>([]);
  const [sidecars, setSidecars] = useState<SidecarStatus[]>([]);
  const [log, setLog] = useState<string[]>([]);
  const { jobs, order, add, apply } = useJobs();

  const push = (line: string) => {
    setLog((l) => [line, ...l].slice(0, 50));
  };

  useEffect(() => {
    void bridge.listTools().then(setTools);
    void bridge.sidecarStatus().then(setSidecars);
    const unlisten = bridge.onJobEvent(apply);
    return () => {
      void unlisten.then((f) => {
        f();
      });
    };
  }, [apply]);

  const pick = async () => {
    const files = await open({ multiple: true, filters: [{ name: "PDF", extensions: ["pdf"] }] });
    return files ?? [];
  };

  const rotate = async () => {
    const files = await pick();
    if (files.length === 0) return;
    try {
      const id = await bridge.submitJob("rotate", files.map((path) => ({ path })), { angle: "90" }, {});
      add(id, "rotate", files, true);
    } catch (e) {
      push(isErrorPayload(e) ? t(`errors.${e.code}`) : String(e));
    }
  };

  const probe = async () => {
    const [file] = await pick();
    if (!file) return;
    try {
      const started = performance.now();
      const doc = await openPdf(file);
      const page = await doc.getPage(doc.numPages);
      push(
        `${file} : ${doc.numPages} pages, dernière page ${page.view.join("×")} ` +
          `(${Math.round(performance.now() - started)} ms)`,
      );
      await doc.loadingTask.destroy();
    } catch (e) {
      push(String(e));
    }
  };

  return (
    <main className="mx-auto max-w-3xl space-y-6 p-8 text-sm">
      <header>
        <h1 className="text-2xl font-semibold">{t("app.name")}</h1>
        <p className="opacity-70">{t("app.tagline")} — écran de diagnostic J0</p>
      </header>

      <section>
        <h2 className="font-semibold">Outils</h2>
        <ul>
          {tools.map((tool) => (
            <li key={tool.id}>
              {t(`tools.${tool.id}.name`)} <code>{JSON.stringify(tool.default_options)}</code>
            </li>
          ))}
        </ul>
      </section>

      <section>
        <h2 className="font-semibold">{t("sidecars.title")}</h2>
        <ul>
          {sidecars.map((s) => (
            <li key={s.id}>
              {s.id} :{" "}
              {s.found
                ? `${t("sidecars.found")} — ${s.version ?? ""}${s.bundled ? ` (${t("sidecars.bundled")})` : ""}`
                : t("sidecars.missing", { tools: s.used_by.join(", ") })}
            </li>
          ))}
        </ul>
      </section>

      <section className="flex gap-2">
        <button className="rounded border px-3 py-1" onClick={() => void rotate()}>
          Pivoter de 90° (lot)
        </button>
        <button className="rounded border px-3 py-1" onClick={() => void probe()}>
          Ouvrir dans pdf.js (lecture par plages)
        </button>
      </section>

      <section>
        <h2 className="font-semibold">Tâches</h2>
        {order.map((id) => {
          const job = jobs[id];
          if (!job) return null;
          return (
            <div key={id} className="mb-2">
              <div>
                {job.toolId} — {job.finished ? `terminé en ${job.elapsedMs ?? 0} ms` : "en cours"}
              </div>
              <ul className="ml-4">
                {job.tasks.map((task, i) => (
                  <li key={i}>
                    {job.files[i]} : {task.status}
                    {task.status === "running" && ` ${task.done}/${task.total}`}
                    {task.status === "failed" && ` — ${t(`errors.${task.error.code}`)}`}
                    {task.status === "succeeded" &&
                      task.outputs.map((o) => (
                        <button key={o} className="ml-2 underline" onClick={() => void bridge.revealInFolder(o)}>
                          Afficher dans le dossier
                        </button>
                      ))}
                  </li>
                ))}
              </ul>
            </div>
          );
        })}
      </section>

      <section>
        <h2 className="font-semibold">Journal</h2>
        <pre className="whitespace-pre-wrap opacity-70">{log.join("\n")}</pre>
      </section>
    </main>
  );
}
