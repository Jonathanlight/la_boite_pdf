import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";

import { bridge } from "@/lib/bridge";

import type { OptionsProps } from "../registry";

export interface OcrOptionsValue {
  languages: string[];
  skip_text_pages: boolean;
  export_text: boolean;
  dpi: number;
}

export const OCR_DEFAULTS: OcrOptionsValue = { languages: ["fra", "eng"], skip_text_pages: true, export_text: false, dpi: 300 };

export function OcrOptions({ value, onChange }: OptionsProps<OcrOptionsValue>) {
  const { t } = useTranslation();
  const [available, setAvailable] = useState<string[] | null>(null);
  useEffect(() => {
    void bridge.ocrLanguages().then(setAvailable, () => { setAvailable([]); });
  }, []);
  const langs = available ?? [];
  const toggle = (l: string) => {
    const next = value.languages.includes(l) ? value.languages.filter((x) => x !== l) : [...value.languages, l];
    if (next.length > 0) onChange({ ...value, languages: next });
  };
  return (
    <div className="flex flex-col gap-4 text-[13px]">
      <fieldset className="flex flex-col gap-1.5">
        <legend className="mb-1.5 font-semibold">{t("ocr.languages")}</legend>
        {available === null ? <span className="text-subtle">…</span> : langs.length === 0 ? (
          <span className="text-xs text-danger">{t("ocr.no_languages")}</span>
        ) : (
          <div className="flex max-h-48 flex-wrap gap-1.5 overflow-y-auto">
            {langs.map((l) => (
              <label key={l} className={`flex h-8 cursor-pointer items-center rounded-lg border px-2.5 ${value.languages.includes(l) ? "border-accent bg-accent-soft font-semibold text-accent-text" : "border-line-strong"}`}>
                <input type="checkbox" checked={value.languages.includes(l)} onChange={() => { toggle(l); }} className="sr-only" />
                {t(`ocr.lang_${l}`, { defaultValue: l })}
              </label>
            ))}
          </div>
        )}
      </fieldset>
      <label className="flex items-center gap-2">
        <input type="checkbox" checked={value.skip_text_pages} onChange={(e) => { onChange({ ...value, skip_text_pages: e.target.checked }); }} className="size-4" />
        {t("ocr.skip_text_pages")}
      </label>
      <label className="flex items-center gap-2">
        <input type="checkbox" checked={value.export_text} onChange={(e) => { onChange({ ...value, export_text: e.target.checked }); }} className="size-4" />
        {t("ocr.export_text")}
      </label>
      <p className="rounded-lg bg-sunken p-2.5 text-xs text-muted">{t("ocr.note")}</p>
    </div>
  );
}
