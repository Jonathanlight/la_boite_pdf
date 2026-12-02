/**
 * HTML → PDF : fichier HTML local, ou page web (réseau utilisé seulement
 * au clic sur « Convertir »). Rendu par le moteur web du système.
 */
import { useState } from "react";
import { useTranslation } from "react-i18next";

import { Icon, ICONS } from "@/components/Icon";
import { bridge, isErrorPayload, type HtmlOptions } from "@/lib/bridge";
import { Field, inputSm, NumberInput, Segmented } from "@/tools/shared/controls";
import { baseName, useUi } from "@/stores/ui";

export function HtmlScreen() {
  const { t } = useTranslation();
  const go = useUi((s) => s.go);
  const [kind, setKind] = useState<"file" | "url">("file");
  const [path, setPath] = useState<string | null>(null);
  const [url, setUrl] = useState("");
  const [paper, setPaper] = useState<HtmlOptions["paper"]>("a4");
  const [landscape, setLandscape] = useState(false);
  const [margin, setMargin] = useState(12);
  const [viewport, setViewport] = useState(1280);
  const [hideBanners, setHideBanners] = useState(true);
  const [busy, setBusy] = useState(false);
  const [result, setResult] = useState<{ ok: boolean; text: string; path?: string } | null>(null);

  const validUrl = /^https?:\/\/\S+\.\S+/.test(url.trim());
  const ready = kind === "file" ? path !== null : validUrl;

  const convert = async () => {
    setBusy(true);
    setResult(null);
    try {
      const source = kind === "file" && path ? { kind: "file" as const, path } : { kind: "url" as const, url: url.trim() };
      const out = await bridge.htmlToPdf({ source, paper, landscape, margin_mm: margin, viewport_width: viewport, hide_banners: hideBanners }, {});
      setResult({ ok: true, text: t("html.done", { name: baseName(out.path) }), path: out.path });
    } catch (e) {
      setResult({ ok: false, text: isErrorPayload(e) ? t(`errors.${e.code}`, { defaultValue: e.message }) : String(e) });
    } finally {
      setBusy(false);
    }
  };

  return (
    <div className="flex min-w-0 flex-1 flex-col">
      <header className="flex h-14 shrink-0 items-center gap-3 border-b border-line bg-surface px-4">
        <button type="button" aria-label={t("nav.back")} onClick={() => { go({ name: "home" }); }} className="flex size-9 items-center justify-center rounded-lg hover:bg-sunken">
          <Icon d={ICONS.back} />
        </button>
        <div className="flex flex-col">
          <h1 className="text-[15px] font-semibold">{t("tools.html_to_pdf.name")}</h1>
          <p className="text-xs text-subtle">{t("tools.html_to_pdf.description")}</p>
        </div>
      </header>
      <div className="flex min-h-0 flex-1 justify-center overflow-y-auto p-8">
        <div className="flex w-full max-w-xl flex-col gap-5 text-[13px]">
          <Segmented label={t("html.source")} value={kind} options={["file", "url"] as const} columns={2} render={(k) => t(`html.source_${k}`)} onChange={setKind} />
          {kind === "file" ? (
            <button
              type="button"
              onClick={() => {
                void bridge.pickFiles(["html", "htm"], false).then(([f]) => {
                  if (f) setPath(f);
                });
              }}
              className="h-11 truncate rounded-[10px] border border-dashed border-line-strong px-4 hover:bg-sunken"
            >
              {path ? baseName(path) : t("html.choose_file")}
            </button>
          ) : (
            <Field label={t("html.url")} hint={t("html.url_hint")}>
              <input type="url" inputMode="url" placeholder="https://…" value={url} onChange={(e) => { setUrl(e.target.value); }} className={inputSm} />
            </Field>
          )}
          <div className="grid grid-cols-2 gap-4">
            <Segmented label={t("html.paper")} value={paper} options={["a4", "letter"] as const} columns={2} render={(k) => t(`images.size_${k}`)} onChange={setPaper} />
            <Segmented label={t("images.orientation")} value={landscape ? "landscape" : "portrait"} options={["portrait", "landscape"] as const} columns={2} render={(k) => t(`images.orient_${k}`)} onChange={(v) => { setLandscape(v === "landscape"); }} />
          </div>
          <div className="grid grid-cols-2 gap-4">
            <Field label={t("images.margin")}><NumberInput value={margin} min={0} max={50} onChange={setMargin} suffix="mm" /></Field>
            <Field label={t("html.viewport")} hint={t("html.viewport_hint")}><NumberInput value={viewport} min={320} max={3840} step={10} onChange={(n) => { setViewport(Math.round(n)); }} suffix="px" /></Field>
          </div>
          <label className="flex items-center gap-2">
            <input type="checkbox" checked={hideBanners} onChange={(e) => { setHideBanners(e.target.checked); }} className="size-4" />
            {t("html.hide_banners")}
          </label>
          <button type="button" disabled={!ready || busy} onClick={() => void convert()} className="h-11 rounded-[10px] bg-accent text-sm font-semibold text-on-accent hover:bg-accent-hover disabled:opacity-40">
            {busy ? t("html.converting") : t("html.convert")}
          </button>
          {kind === "url" && <p className="text-xs text-subtle">{t("html.network_note")}</p>}
          {result && (
            <div role="status" className={`flex items-center gap-3 rounded-xl p-3 ${result.ok ? "bg-success-soft text-success" : "bg-danger-soft text-danger"}`}>
              <span className="flex-1">{result.text}</span>
              {result.path && (
                <button type="button" onClick={() => void bridge.revealInFolder(result.path ?? "")} className="font-semibold underline">{t("jobs.reveal")}</button>
              )}
            </div>
          )}
          <p className="rounded-lg bg-sunken p-3 text-xs leading-relaxed text-muted">{t("html.limits")}</p>
        </div>
      </div>
    </div>
  );
}
