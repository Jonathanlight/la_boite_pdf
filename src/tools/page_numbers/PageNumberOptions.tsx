import { useTranslation } from "react-i18next";

import type { OptionsProps } from "../registry";
import { Field, inputSm, NumberInput, PageSelectionField, type PageSelection } from "../shared/controls";

const ANCHORS = [
  "top_left", "top_center", "top_right",
  "middle_left", "middle_center", "middle_right",
  "bottom_left", "bottom_center", "bottom_right",
] as const;
type Anchor = (typeof ANCHORS)[number];
const FONTS = ["helvetica", "helvetica_bold", "times", "times_bold", "courier"] as const;

export interface PageNumberOptionsValue {
  position: Anchor;
  margin_x: number;
  margin_y: number;
  first_page: number;
  start_number: number;
  pages: PageSelection;
  format: string;
  font: (typeof FONTS)[number];
  size: number;
  color: string;
  facing: boolean;
}

export const PAGE_NUMBER_DEFAULTS: PageNumberOptionsValue = {
  position: "bottom_center",
  margin_x: 36,
  margin_y: 28,
  first_page: 1,
  start_number: 1,
  pages: { kind: "all" },
  format: "{n}",
  font: "helvetica",
  size: 10,
  color: "#000000",
  facing: false,
};

export function PageNumberOptions({ value, onChange }: OptionsProps<PageNumberOptionsValue>) {
  const { t } = useTranslation();
  const presets = ["{n}", t("numbers.preset_page_of")];
  const set = <K extends keyof PageNumberOptionsValue>(k: K, v: PageNumberOptionsValue[K]) => {
    onChange({ ...value, [k]: v });
  };
  return (
    <div className="flex flex-col gap-4 text-[13px]">
      <fieldset className="flex flex-col gap-2">
        <legend className="mb-2 font-semibold">{t("numbers.position")}</legend>
        <div className="grid w-[132px] grid-cols-3 gap-1 rounded-lg border border-line-strong bg-white p-1.5" role="radiogroup" aria-label={t("numbers.position")}>
          {ANCHORS.map((a) => (
            <button
              key={a}
              type="button"
              role="radio"
              aria-checked={value.position === a}
              aria-label={t(`numbers.anchor_${a}`)}
              onClick={() => { set("position", a); }}
              className={`h-9 rounded-md ${value.position === a ? "bg-accent" : "bg-[#EDEDEA] hover:bg-[#DEDED9]"}`}
            />
          ))}
        </div>
      </fieldset>
      <Field label={t("numbers.format")} hint={t("numbers.format_hint")}>
        <select
          value={presets.includes(value.format) ? value.format : "custom"}
          onChange={(e) => { if (e.target.value !== "custom") set("format", e.target.value); }}
          className={inputSm}
        >
          <option value="{n}">1, 2, 3…</option>
          <option value={presets[1]}>{presets[1]?.replace("{n}", "1").replace("{total}", "10")}</option>
          <option value="custom">{t("numbers.custom")}</option>
        </select>
        <input value={value.format} maxLength={120} onChange={(e) => { set("format", e.target.value); }} className={inputSm} aria-label={t("numbers.format")} />
      </Field>
      <div className="grid grid-cols-2 gap-3">
        <Field label={t("numbers.first_page")}><NumberInput value={value.first_page} min={1} onChange={(n) => { set("first_page", Math.max(1, Math.round(n))); }} /></Field>
        <Field label={t("numbers.start_number")}><NumberInput value={value.start_number} onChange={(n) => { set("start_number", Math.round(n)); }} /></Field>
      </div>
      <PageSelectionField label={t("numbers.range")} value={value.pages} onChange={(v) => { set("pages", v); }} />
      <div className="grid grid-cols-2 gap-3">
        <Field label={t("numbers.font")}>
          <select value={value.font} onChange={(e) => { set("font", e.target.value as PageNumberOptionsValue["font"]); }} className={inputSm}>
            {FONTS.map((f) => (<option key={f} value={f}>{t(`numbers.font_${f}`)}</option>))}
          </select>
        </Field>
        <Field label={t("numbers.size")}><NumberInput value={value.size} min={4} max={96} onChange={(n) => { set("size", n); }} suffix="pt" /></Field>
      </div>
      <div className="grid grid-cols-2 gap-3">
        <Field label={t("numbers.margin_x")}><NumberInput value={value.margin_x} min={0} max={300} onChange={(n) => { set("margin_x", n); }} suffix="pt" /></Field>
        <Field label={t("numbers.margin_y")}><NumberInput value={value.margin_y} min={0} max={300} onChange={(n) => { set("margin_y", n); }} suffix="pt" /></Field>
      </div>
      <label className="flex items-center gap-2">
        {t("numbers.color")}
        <input type="color" value={value.color} onChange={(e) => { set("color", e.target.value); }} className="h-8 w-12 cursor-pointer rounded border border-line-strong" />
      </label>
      <label className="flex items-start gap-2">
        <input type="checkbox" checked={value.facing} onChange={(e) => { set("facing", e.target.checked); }} className="mt-0.5 size-4" />
        <span>{t("numbers.facing")}<span className="block text-xs text-muted">{t("numbers.facing_hint")}</span></span>
      </label>
    </div>
  );
}
