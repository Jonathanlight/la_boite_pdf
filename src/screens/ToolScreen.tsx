/**
 * Écran commun à tous les outils : dépôt de fichiers, miniatures, aperçu,
 * réglages à droite, sortie et file de tâches.
 */
import { useCallback, useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";

import { Dropzone, useFileDrop } from "@/components/Dropzone";
import { Icon, ICONS } from "@/components/Icon";
import { JobQueue } from "@/components/JobQueue";
import { PageGrid } from "@/components/PageGrid";
import { PageThumb } from "@/components/PageThumb";
import { bridge, isErrorPayload, type PdfInfo } from "@/lib/bridge";
import { imagePreview } from "@/components/edit/EditOverlay";
import { forgetDocument } from "@/lib/render";
import { useJobs } from "@/stores/jobs";
import { usePasswords } from "@/stores/passwords";
import { baseName, useUi } from "@/stores/ui";
import { CATALOG, isAvailable } from "@/tools/catalog";
import { isImagePath, TOOL_UI } from "@/tools/registry";

interface FileItem {
  path: string;
  info?: PdfInfo;
  error?: string;
  skipped?: boolean;
}

/** Interroge Rust ; demande le mot de passe si besoin, jusqu'à succès ou abandon. */
async function inspect(path: string): Promise<FileItem> {
  let wrong = false;
  for (;;) {
    const password = usePasswords.getState().get(path);
    try {
      const info = await bridge.inspectPdf(password !== undefined ? { path, password } : { path });
      return { path, info };
    } catch (e) {
      if (!isErrorPayload(e)) return { path, error: "internal" };
      if (e.code !== "password_required" && e.code !== "wrong_password") return { path, error: e.code };
      wrong = wrong || e.code === "wrong_password";
      const answer = await usePasswords.getState().request(path, wrong);
      if (answer === null) return { path, skipped: true, error: "password_required" };
      wrong = true;
    }
  }
}

/** Aperçu d'une image d'entrée (outils PDF qui acceptent aussi les images). */
function ImageThumb({ path, className }: { path: string; className: string }) {
  const [src, setSrc] = useState<string | null>(null);
  const [failed, setFailed] = useState(false);
  useEffect(() => {
    let alive = true;
    imagePreview(path).then(
      (u) => { if (alive) setSrc(u); },
      () => { if (alive) setFailed(true); },
    );
    return () => { alive = false; };
  }, [path]);
  if (failed) return <div className={`${className} flex items-center justify-center bg-danger-soft text-danger`}><Icon d={ICONS.alert} size={20} /></div>;
  return src ? <img src={src} alt="" className={`${className} object-contain`} /> : <div className={`${className} animate-pulse bg-sunken`} />;
}

export function ToolScreen({ toolId, initialFiles }: { toolId: string; initialFiles?: string[] }) {
  const { t } = useTranslation();
  const { go, addRecent } = useUi();
  const addJob = useJobs((s) => s.add);
  const entry = CATALOG.find((x) => x.id === toolId);
  const ui = TOOL_UI[toolId];
  const aiDisabled = entry?.category === "intelligence" && !useUi.getState().prefs.intelligence;
  const available = isAvailable(toolId) && ui !== undefined && !aiDisabled;
  const accepts = ui?.accepts ?? ["pdf"];
  const pdfInput = accepts.includes("pdf");
  /** Fichier à inspecter comme un PDF (une image passe telle quelle au cœur). */
  const isPdfFile = useCallback((path: string) => pdfInput && !isImagePath(path), [pdfInput]);
  const [missing, setMissing] = useState<string | null>(null);
  useEffect(() => {
    if (!ui?.requires) return;
    const id = ui.requires;
    void bridge.sidecarStatus().then((list) => {
      setMissing(list.find((s) => s.id === id)?.found === false ? id : null);
    });
  }, [ui?.requires]);

  const [files, setFiles] = useState<FileItem[]>([]);
  const [selected, setSelected] = useState<string | null>(null);
  const [options, setOptions] = useState<unknown>(ui?.defaults ?? {});
  const [outputDir, setOutputDir] = useState<string | null>(() => useUi.getState().prefs.output_dir);
  const [suffix, setSuffix] = useState(ui?.suffix ?? "");
  const [zip, setZip] = useState(false);
  const [keepProtection, setKeepProtection] = useState(true);
  /** Rotation par fichier (fusion). */
  const [rotations, setRotations] = useState<Record<string, number>>({});
  const dragFrom = useRef<number | null>(null);
  const [submitError, setSubmitError] = useState<string | null>(null);

  const known = useRef(new Set<string>());
  useEffect(() => {
    known.current = new Set(files.map((f) => f.path));
  }, [files]);

  const addFiles = useCallback(
    (paths: string[]) => {
      const fresh = [...new Set(paths)].filter((p) => !known.current.has(p));
      if (fresh.length === 0) return;
      fresh.forEach((p) => known.current.add(p));
      setFiles((prev) => [...prev, ...fresh.map((path) => ({ path }))]);
      setSelected((s) => s ?? fresh[0] ?? null);
      const pdfs = fresh.filter(isPdfFile);
      if (pdfs.length === 0) return;
      // Inspection séquentielle : une seule demande de mot de passe à la fois.
      void (async () => {
        for (const p of pdfs) {
          addRecent(p);
          const item = await inspect(p);
          setFiles((cur) => cur.map((f) => (f.path === p ? item : f)));
        }
      })();
    },
    [addRecent, isPdfFile],
  );

  // Fichiers transmis par le système (menu contextuel, « Ouvrir avec »).
  useEffect(() => {
    if (initialFiles && initialFiles.length > 0) addFiles(initialFiles);
    // Une seule fois, à l'ouverture de l'écran.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  const { hovering, rejected, choose } = useFileDrop(accepts, addFiles);

  const ready = files.filter((f) => (isPdfFile(f.path) ? f.info : !f.error));
  const selectedItem = files.find((f) => f.path === selected) ?? files[0];

  const run = async () => {
    setSubmitError(null);
    try {
      const inputs = ready.map((f) => {
        const password = usePasswords.getState().get(f.path);
        return password !== undefined ? { path: f.path, password } : { path: f.path };
      });
      const opts = ui?.combined && toolId === "merge"
        ? { ...(options as object), rotations: ready.map((f) => rotations[f.path] ?? 0) }
        : options;
      const id = await bridge.submitJob(toolId, inputs, opts, { dir: outputDir, suffix, zip: ui?.multiOutput ? zip : false, keep_protection: keepProtection });
      addJob(id, toolId, ready.map((f) => f.path), !ui?.combined);
    } catch (e) {
      setSubmitError(isErrorPayload(e) ? t(`errors.${e.code}`, { defaultValue: e.message }) : String(e));
    }
  };

  const moveFile = (from: number, to: number) => {
    setFiles((prev) => {
      if (to < 0 || to >= prev.length || from === to) return prev;
      const next = prev.slice();
      const [moved] = next.splice(from, 1);
      if (moved) next.splice(to, 0, moved);
      return next;
    });
  };
  const sortByName = () => {
    setFiles((prev) => [...prev].sort((a, b) => baseName(a.path).localeCompare(baseName(b.path), undefined, { numeric: true })));
  };
  const minFiles = ui?.minFiles ?? 1;
  const Options = ui?.Options;

  const remove = (path: string) => {
    forgetDocument(path);
    setFiles((prev) => prev.filter((f) => f.path !== path));
  };

  return (
    <div className="flex min-w-0 flex-1 flex-col">
      <header className="flex h-14 shrink-0 items-center gap-3 border-b border-line bg-surface px-4">
        <button
          type="button"
          aria-label={t("nav.back")}
          onClick={() => {
            go({ name: "home" });
          }}
          className="flex size-9 items-center justify-center rounded-lg hover:bg-sunken"
        >
          <Icon d={ICONS.back} />
        </button>
        {entry && <Icon d={entry.icon} className="text-accent-text" />}
        <div className="flex flex-col">
          <h1 className="text-[15px] font-semibold">{t(`tools.${toolId}.name`)}</h1>
          <p className="text-xs text-subtle">{t(`tools.${toolId}.description`)}</p>
        </div>
      </header>

      {available && missing ? (
        <div className="flex flex-1 flex-col items-center justify-center gap-3 p-8 text-center">
          <Icon d={ICONS.alert} size={28} className="text-warning" />
          <p className="text-lg font-semibold">{t("tool.missing_title")}</p>
          <p className="max-w-md text-sm text-muted">{t(`tool.missing_${missing}`)}</p>
        </div>
      ) : !available ? (
        <div className="flex flex-1 flex-col items-center justify-center gap-3 p-8 text-center">
          <span className="flex size-14 items-center justify-center rounded-2xl bg-sunken text-muted">
            <Icon d={entry?.icon ?? ICONS.file} size={26} />
          </span>
          <p className="text-lg font-semibold">{t(`tools.${toolId}.name`)}</p>
          <p className="max-w-sm text-sm text-muted">{aiDisabled && isAvailable(toolId) ? t("ai.disabled") : t("tool.unavailable", { n: entry?.milestone ?? 0 })}</p>
        </div>
      ) : (
        <div className="flex min-h-0 flex-1">
          <section className="flex min-w-0 flex-1 flex-col">
            {files.length === 0 ? (
              <div className="flex flex-1 p-8">
                <Dropzone accepts={accepts} hovering={hovering} rejected={rejected} onChoose={() => void choose()} />
              </div>
            ) : (
              <>
                <div className="flex shrink-0 flex-col gap-2 border-b border-line px-6 pt-4 pb-3">
                  <div className="flex items-center">
                    <h2 className="text-sm font-semibold">{t("files.title", { count: files.length })}</h2>
                    {files.length > 1 && (
                      <button type="button" onClick={sortByName} className="ml-auto text-[13px] text-subtle hover:text-ink">{t("files.sort_name")}</button>
                    )}
                    <button type="button" onClick={() => void choose()} className={`${files.length > 1 ? "ml-4" : "ml-auto"} flex items-center gap-1 text-[13px] font-medium text-accent-text hover:underline`}>
                      <Icon d={ICONS.plus} size={14} />
                      {t("files.add_more")}
                    </button>
                    <button type="button" onClick={() => { files.forEach((f) => { forgetDocument(f.path); }); setFiles([]); }} className="ml-4 text-[13px] text-subtle hover:text-ink">
                      {t("files.clear")}
                    </button>
                  </div>
                  <ul className={`flex gap-3 overflow-x-auto pb-1 ${hovering ? "rounded-xl outline-2 outline-dashed outline-accent" : ""}`}>
                    {files.map((f, index) => (
                      <li
                        key={f.path}
                        draggable
                        onDragStart={() => { dragFrom.current = index; }}
                        onDragOver={(e) => { e.preventDefault(); }}
                        onDrop={() => {
                          if (dragFrom.current !== null) moveFile(dragFrom.current, index);
                          dragFrom.current = null;
                        }}
                        className="group relative shrink-0"
                      >
                        <button
                          type="button"
                          aria-pressed={selectedItem?.path === f.path}
                          aria-label={t("files.preview", { name: baseName(f.path) })}
                          onClick={() => { setSelected(f.path); }}
                          className={`flex w-[124px] flex-col items-center gap-1.5 rounded-xl border p-2 transition-colors ${
                            selectedItem?.path === f.path ? "border-accent bg-accent-soft" : "border-transparent hover:bg-sunken"
                          }`}
                        >
                          {ui.combined && <span className="absolute top-1 left-2 rounded bg-surface px-1.5 text-[11px] font-semibold text-muted shadow-card">{index + 1}</span>}
                          {isImagePath(f.path) ? (
                            <ImageThumb path={f.path} className="h-[102px] w-[72px] rounded-[3px] bg-surface shadow-[0_1px_3px_rgb(0_0_0/0.18)]" />
                          ) : !isPdfFile(f.path) ? (
                            <div className="flex h-[102px] w-[72px] items-center justify-center rounded-[3px] bg-surface text-[11px] font-bold uppercase text-subtle shadow-[0_1px_3px_rgb(0_0_0/0.18)]">
                              {f.path.split(".").pop()}
                            </div>
                          ) : f.info ? (
                            <span style={{ transform: `rotate(${rotations[f.path] ?? 0}deg)` }} className="transition-transform">
                              <PageThumb path={f.path} page={1} width={72} />
                            </span>
                          ) : (
                            <div className={`flex h-[102px] w-[72px] items-center justify-center rounded-[3px] ${f.error ? "bg-danger-soft text-danger" : "animate-pulse bg-sunken"}`}>
                              {f.error && <Icon d={f.skipped ? ICONS.lock : ICONS.alert} size={20} />}
                            </div>
                          )}
                          <span className="w-full truncate text-center text-xs font-medium" title={f.path}>{baseName(f.path)}</span>
                          <span className={`text-[11px] ${f.error ? "text-danger" : "text-subtle"}`}>
                            {!isPdfFile(f.path)
                              ? isImagePath(f.path) && pdfInput ? t("files.image_page") : ""
                              : f.info
                              ? f.info.encrypted
                                ? `${t("files.locked")} · ${t("files.pages", { count: f.info.page_count })}`
                                : t("files.pages", { count: f.info.page_count })
                              : f.error
                                ? t(`errors.${f.error}`)
                                : "…"}
                          </span>
                        </button>
                        {ui.combined && (
                          <div className="mt-1 flex justify-center gap-1 text-xs">
                            <button type="button" aria-label={t("files.move_before")} disabled={index === 0} onClick={() => { moveFile(index, index - 1); }} className="rounded px-1.5 hover:bg-sunken disabled:opacity-30">←</button>
                            <button
                              type="button"
                              aria-label={t("files.rotate_file")}
                              onClick={() => { setRotations((r) => ({ ...r, [f.path]: ((r[f.path] ?? 0) + 90) % 360 })); }}
                              className="rounded px-1.5 hover:bg-sunken"
                            >
                              ↻ {rotations[f.path] ?? 0}°
                            </button>
                            <button type="button" aria-label={t("files.move_after")} disabled={index === files.length - 1} onClick={() => { moveFile(index, index + 1); }} className="rounded px-1.5 hover:bg-sunken disabled:opacity-30">→</button>
                          </div>
                        )}
                        <button
                          type="button"
                          aria-label={t("files.remove", { name: baseName(f.path) })}
                          onClick={() => { remove(f.path); }}
                          className="absolute top-1 right-1 flex size-6 items-center justify-center rounded-full bg-surface text-muted opacity-0 shadow-card transition-opacity group-hover:opacity-100 focus-visible:opacity-100"
                        >
                          <Icon d={ICONS.close} size={12} />
                        </button>
                      </li>
                    ))}
                  </ul>
                </div>
                <div className="min-h-0 flex-1 bg-canvas">
                  {selectedItem && isPdfFile(selectedItem.path) && selectedItem.info && (
                    <PageGrid key={selectedItem.path} path={selectedItem.path} pageCount={selectedItem.info.page_count} thumbWidth={120} />
                  )}
                  {selectedItem && pdfInput && isImagePath(selectedItem.path) && (
                    <div className="flex h-full items-center justify-center p-8">
                      <ImageThumb key={selectedItem.path} path={selectedItem.path} className="max-h-full max-w-full bg-white shadow-[0_4px_20px_rgb(0_0_0/0.18)]" />
                    </div>
                  )}
                </div>
              </>
            )}
          </section>

          <aside aria-label={t("tool.options")} className="flex w-[320px] shrink-0 flex-col gap-6 overflow-y-auto border-l border-line bg-surface p-5">
            <div className="flex flex-col gap-4">
              <h2 className="text-sm font-semibold">{t("tool.options")}</h2>
              {Options && <Options value={options} onChange={setOptions} files={ready.map((f) => f.path)} />}
            </div>

            <div className="flex flex-col gap-3 border-t border-line pt-5">
              <h2 className="text-sm font-semibold">{t("tool.output")}</h2>
              <div className="flex items-center gap-2 text-[13px]">
                <Icon d={ICONS.folder} size={15} className="shrink-0 text-subtle" />
                <span className="truncate" title={outputDir ?? undefined}>{outputDir ? baseName(outputDir) : t("tool.output_same")}</span>
                <button
                  type="button"
                  onClick={() => {
                    void bridge.pickFolder().then((d) => {
                      if (d) setOutputDir(d);
                    });
                  }}
                  className="ml-auto shrink-0 text-[13px] font-medium text-accent-text hover:underline"
                >
                  {t("tool.output_change")}
                </button>
              </div>
              <label className="flex items-center gap-2 text-[13px]">
                <span className="text-muted">{t("tool.suffix")}</span>
                <input
                  value={suffix}
                  onChange={(e) => { setSuffix(e.target.value); }}
                  className="h-8 min-w-0 flex-1 rounded-lg border border-line-strong bg-surface px-2.5 outline-none focus:border-accent"
                />
              </label>
              {toolId !== "unlock" && toolId !== "protect" && ready.some((f) => f.info?.encrypted) && (
                <label className="flex items-start gap-2 text-[13px]">
                  <input type="checkbox" checked={keepProtection} onChange={(e) => { setKeepProtection(e.target.checked); }} className="mt-0.5 size-4" />
                  <span>{t("tool.keep_protection")}<span className="block text-xs text-muted">{t("tool.keep_protection_hint")}</span></span>
                </label>
              )}
              {ui.multiOutput && (
                <label className="flex items-center gap-2 text-[13px]">
                  <input type="checkbox" checked={zip} onChange={(e) => { setZip(e.target.checked); }} className="size-4" />
                  {t("tool.zip")}
                </label>
              )}
              <p className="flex items-center gap-1.5 text-xs text-subtle">
                <Icon d={ICONS.shield} size={13} className="text-success" />
                {t("tool.never_overwrite")}
              </p>
            </div>

            <div className="flex flex-col gap-2">
              <button
                type="button"
                disabled={ready.length < minFiles || (ui.ready ? !ui.ready(options) : false)}
                onClick={() => void run()}
                className="h-11 rounded-[10px] bg-accent text-sm font-semibold text-on-accent transition-colors hover:bg-accent-hover disabled:cursor-not-allowed disabled:opacity-40"
              >
                {t("tool.run", { tool: t(`tools.${toolId}.name`), count: ready.length })}
              </button>
              {ready.length > 0 && ready.length < minFiles && <p className="text-xs text-muted">{t("tool.min_files", { count: minFiles })}</p>}
              {submitError && <p role="alert" className="text-xs text-danger">{submitError}</p>}
            </div>

            <JobQueue toolId={toolId} />
          </aside>
        </div>
      )}
    </div>
  );
}
