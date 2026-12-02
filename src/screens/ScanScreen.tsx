/**
 * Écran « Numériser » : pages importées ou reçues du téléphone, aperçu
 * des traitements (recadrage, redressement, filtre), ordre des pages,
 * puis création du PDF.
 */
import { useCallback, useEffect, useState } from "react";
import { useTranslation } from "react-i18next";

import { Icon, ICONS } from "@/components/Icon";
import { JobQueue } from "@/components/JobQueue";
import { MobileReceiver } from "@/components/scan/MobileReceiver";
import { bridge, isErrorPayload, type ScanEnhance } from "@/lib/bridge";
import { useJobs } from "@/stores/jobs";
import { baseName, useUi } from "@/stores/ui";

const IMAGE_EXT = ["jpg", "jpeg", "png", "webp", "tif", "tiff", "heic", "heif"];

function Preview({ path, enhance }: { path: string; enhance: ScanEnhance }) {
  const [src, setSrc] = useState<string | null>(null);
  const [failed, setFailed] = useState(false);
  useEffect(() => {
    let alive = true;
    let url: string | null = null;
    const timer = window.setTimeout(() => {
      bridge.scanPreview(path, enhance).then(
        (bytes) => {
          if (!alive) return;
          url = URL.createObjectURL(new Blob([bytes], { type: "image/png" }));
          setSrc(url);
        },
        () => {
          if (alive) setFailed(true);
        },
      );
    }, 120);
    return () => {
      alive = false;
      window.clearTimeout(timer);
      if (url) URL.revokeObjectURL(url);
    };
  }, [path, enhance]);
  if (failed) return <div className="flex h-full items-center justify-center text-danger"><Icon d={ICONS.alert} /></div>;
  return src ? <img src={src} alt="" className="h-full w-full object-contain" /> : <div className="h-full w-full animate-pulse bg-sunken" />;
}

export function ScanScreen() {
  const { t } = useTranslation();
  const go = useUi((s) => s.go);
  const addJob = useJobs((s) => s.add);
  const [pages, setPages] = useState<string[]>([]);
  const [selected, setSelected] = useState<string | null>(null);
  const [enhance, setEnhance] = useState<ScanEnhance>({ crop: true, deskew: true, mode: "gray" });
  const [pageSize, setPageSize] = useState<"a4" | "letter" | "fit">("a4");
  const [mobile, setMobile] = useState(false);
  const [message, setMessage] = useState<string | null>(null);

  const add = useCallback((paths: string[]) => {
    setPages((p) => [...p, ...paths.filter((x) => !p.includes(x))]);
    setSelected((s) => s ?? paths[0] ?? null);
  }, []);
  const onMobileFile = useCallback((path: string) => { add([path]); }, [add]);

  const importImages = async () => {
    add(await bridge.pickFiles(IMAGE_EXT, true));
  };

  const move = (i: number, d: -1 | 1) => {
    setPages((p) => {
      const next = [...p];
      const [it] = next.splice(i, 1);
      if (it) next.splice(Math.max(0, Math.min(next.length, i + d)), 0, it);
      return next;
    });
  };

  const create = async () => {
    setMessage(null);
    try {
      const id = await bridge.submitJob("scan", pages.map((path) => ({ path })), { enhance, page_size: pageSize }, { suffix: "" });
      addJob(id, "scan", pages, false);
    } catch (e) {
      setMessage(isErrorPayload(e) ? t(`errors.${e.code}`, { defaultValue: e.message }) : String(e));
    }
  };

  const current = selected && pages.includes(selected) ? selected : pages[0];

  return (
    <div className="flex min-w-0 flex-1 flex-col">
      <header className="flex h-14 shrink-0 items-center gap-3 border-b border-line bg-surface px-4">
        <button type="button" aria-label={t("nav.back")} onClick={() => { go({ name: "home" }); }} className="flex size-9 items-center justify-center rounded-lg hover:bg-sunken">
          <Icon d={ICONS.back} />
        </button>
        <h1 className="text-sm font-semibold">{t("tools.scan.name")}</h1>
        <div className="ml-auto flex gap-2">
          <button type="button" onClick={() => void importImages()} className="h-9 rounded-[10px] border border-line-strong px-3 text-[13px] font-medium hover:bg-sunken">{t("scan.import")}</button>
          <button type="button" aria-pressed={mobile} onClick={() => { setMobile((m) => !m); }} className={`h-9 rounded-[10px] border px-3 text-[13px] font-medium ${mobile ? "border-accent bg-accent-soft text-accent-text" : "border-line-strong hover:bg-sunken"}`}>{t("scan.from_mobile")}</button>
          <button type="button" disabled={pages.length === 0} onClick={() => void create()} className="h-9 rounded-[10px] bg-accent px-4 text-[13px] font-semibold text-on-accent hover:bg-accent-hover disabled:opacity-40">{t("scan.create", { count: pages.length })}</button>
        </div>
      </header>

      <div className="flex min-h-0 flex-1">
        <aside aria-label={t("scan.pages")} className="flex w-[180px] shrink-0 flex-col gap-2 overflow-y-auto border-r border-line bg-sidebar p-3">
          {pages.map((p, i) => (
            <div key={p} className={`group relative rounded-lg border p-1 ${p === current ? "border-accent" : "border-line"}`}>
              <button type="button" onClick={() => { setSelected(p); }} className="block h-36 w-full" aria-label={t("scan.page_n", { n: i + 1 })}>
                <Preview path={p} enhance={enhance} />
              </button>
              <span className="absolute left-1.5 top-1.5 rounded bg-surface/90 px-1.5 text-[11px] font-semibold">{i + 1}</span>
              <div className="absolute right-1 top-1 hidden gap-0.5 group-hover:flex">
                <button type="button" aria-label={t("workflows.up")} onClick={() => { move(i, -1); }} className="flex size-6 items-center justify-center rounded bg-surface/90"><Icon d="M6 15l6-6 6 6" size={12} /></button>
                <button type="button" aria-label={t("workflows.down")} onClick={() => { move(i, 1); }} className="flex size-6 items-center justify-center rounded bg-surface/90"><Icon d="M6 9l6 6 6-6" size={12} /></button>
                <button type="button" aria-label={t("vault.delete")} onClick={() => { setPages((all) => all.filter((x) => x !== p)); }} className="flex size-6 items-center justify-center rounded bg-surface/90 text-danger"><Icon d={ICONS.close} size={12} /></button>
              </div>
            </div>
          ))}
          {pages.length === 0 && <p className="p-2 text-xs text-subtle">{t("scan.empty")}</p>}
        </aside>

        <section className="flex min-w-0 flex-1 items-center justify-center bg-canvas p-6">
          {current ? (
            <div className="h-full max-h-[calc(100vh-140px)] w-full max-w-3xl bg-white shadow-[0_4px_20px_rgb(0_0_0/0.18)]">
              <Preview path={current} enhance={enhance} />
            </div>
          ) : (
            <div className="flex max-w-sm flex-col items-center gap-3 text-center text-sm text-muted">
              <Icon d="M4 7V4h3M17 4h3v3M20 17v3h-3M7 20H4v-3M4 12h16" size={32} />
              <p>{t("scan.intro")}</p>
            </div>
          )}
        </section>

        <aside aria-label={t("scan.settings")} className="flex w-[300px] shrink-0 flex-col gap-4 overflow-y-auto border-l border-line bg-surface p-[18px] text-[13px]">
          {mobile && <MobileReceiver onFile={onMobileFile} onClose={() => { setMobile(false); }} />}
          <section className="flex flex-col gap-2.5">
            <h2 className="text-sm font-semibold">{t("scan.settings")}</h2>
            <label className="flex items-center gap-2"><input type="checkbox" checked={enhance.crop} onChange={(e) => { setEnhance({ ...enhance, crop: e.target.checked }); }} className="size-4" />{t("scan.crop")}</label>
            <label className="flex items-center gap-2"><input type="checkbox" checked={enhance.deskew} onChange={(e) => { setEnhance({ ...enhance, deskew: e.target.checked }); }} className="size-4" />{t("scan.deskew")}</label>
            <div role="radiogroup" aria-label={t("scan.mode")} className="grid grid-cols-3 gap-1">
              {(["color", "gray", "black_white"] as const).map((m) => (
                <button key={m} type="button" role="radio" aria-checked={enhance.mode === m} onClick={() => { setEnhance({ ...enhance, mode: m }); }} className={`h-9 rounded-lg border text-xs ${enhance.mode === m ? "border-accent bg-accent-soft font-semibold text-accent-text" : "border-line-strong hover:bg-sunken"}`}>
                  {t(`scan.mode_${m}`)}
                </button>
              ))}
            </div>
            <label className="flex items-center gap-2">
              <span className="text-muted">{t("images.page_size")}</span>
              <select value={pageSize} onChange={(e) => { setPageSize(e.target.value as typeof pageSize); }} className="h-9 rounded-lg border border-line-strong bg-surface px-2">
                <option value="a4">A4</option>
                <option value="letter">Letter</option>
                <option value="fit">{t("scan.fit")}</option>
              </select>
            </label>
          </section>
          {message && <p role="alert" className="text-xs text-danger">{message}</p>}
          <JobQueue toolId="scan" />
          <p className="mt-auto rounded-[10px] bg-sunken p-3 text-xs leading-relaxed text-muted">{t("scan.limits")}</p>
          {current && <p className="text-xs text-subtle" title={current}>{baseName(current)}</p>}
        </aside>
      </div>
    </div>
  );
}
