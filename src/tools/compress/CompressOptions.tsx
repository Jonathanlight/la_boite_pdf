import { useTranslation } from "react-i18next";

import type { OptionsProps } from "../registry";

const LEVELS = ["extreme", "recommended", "low"] as const;
export interface CompressOptionsValue {
  level: (typeof LEVELS)[number];
}
export const COMPRESS_DEFAULTS: CompressOptionsValue = { level: "recommended" };

export function CompressOptions({ value, onChange }: OptionsProps<CompressOptionsValue>) {
  const { t } = useTranslation();
  return (
    <fieldset className="flex flex-col gap-2 text-[13px]">
      <legend className="mb-2 font-semibold">{t("compress.level")}</legend>
      {LEVELS.map((l) => (
        <label key={l} className={`flex cursor-pointer gap-3 rounded-xl border p-3 ${value.level === l ? "border-accent bg-accent-soft" : "border-line hover:bg-sunken"}`}>
          <input type="radio" name="level" checked={value.level === l} onChange={() => { onChange({ level: l }); }} className="mt-0.5 accent-[var(--accent)]" />
          <span className="flex flex-col gap-0.5">
            <span className="font-semibold">{t(`compress.${l}`)}</span>
            <span className="text-xs text-muted">{t(`compress.${l}_hint`)}</span>
          </span>
        </label>
      ))}
      <p className="mt-1 text-xs text-subtle">{t("compress.note")}</p>
    </fieldset>
  );
}
