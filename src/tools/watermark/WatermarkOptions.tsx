import { useTranslation } from "react-i18next";

import { bridge } from "@/lib/bridge";

import type { OptionsProps } from "../registry";
import { Field, inputSm, NumberInput, PageSelectionField, Segmented, type PageSelection } from "../shared/controls";

const ANCHORS = ["top_left", "top_center", "top_right", "middle_left", "middle_center", "middle_right", "bottom_left", "bottom_center", "bottom_right"] as const;
const FONTS = ["helvetica", "helvetica_bold", "times", "times_bold", "courier"] as const;

type Mark =
  | { type: "text"; text: string; font: (typeof FONTS)[number]; size: number; color: string }
  | { type: "image"; path: string; width: number };

export interface WatermarkOptionsValue {
  mark: Mark;
  position: (typeof ANCHORS)[number];
  placement: "single" | "mosaic";
  opacity: number;
  rotation: number;
  pages: PageSelection;
  below: boolean;
}

export const WATERMARK_DEFAULTS: WatermarkOptionsValue = {
  mark: { type: "text", text: "CONFIDENTIEL", font: "helvetica_bold", size: 60, color: "#C0392B" },
  position: "middle_center",
  placement: "single",
  opacity: 0.3,
  rotation: 45,
  pages: { kind: "all" },
  below: false,
};

export function WatermarkOptions({ value, onChange }: OptionsProps<WatermarkOptionsValue>) {
  const { t } = useTranslation();
  const mark = value.mark;
  const set = (patch: Partial<WatermarkOptionsValue>) => {
    onChange({ ...value, ...patch });
  };
  return (
    <div className="flex flex-col gap-4 text-[13px]">
      <Segmented
        label={t("watermark.type")}
        value={mark.type}
        options={["text", "image"] as const}
        columns={2}
        render={(k) => t(`watermark.type_${k}`)}
        onChange={(k) => {
          set({ mark: k === "text" ? WATERMARK_DEFAULTS.mark : { type: "image", path: "", width: 0.3 } });
        }}
      />
      {mark.type === "text" ? (
        <>
          <Field label={t("watermark.text")}>
            <input value={mark.text} maxLength={200} onChange={(e) => { set({ mark: { ...mark, text: e.target.value } }); }} className={inputSm} />
          </Field>
          <div className="grid grid-cols-2 gap-3">
            <Field label={t("numbers.font")}>
              <select value={mark.font} onChange={(e) => { set({ mark: { ...mark, font: e.target.value as (typeof FONTS)[number] } }); }} className={inputSm}>
                {FONTS.map((f) => <option key={f} value={f}>{t(`numbers.font_${f}`)}</option>)}
              </select>
            </Field>
            <Field label={t("numbers.size")}><NumberInput value={mark.size} min={4} max={400} onChange={(n) => { set({ mark: { ...mark, size: n } }); }} suffix="pt" /></Field>
          </div>
          <label className="flex items-center gap-2">
            {t("numbers.color")}
            <input type="color" value={mark.color} onChange={(e) => { set({ mark: { ...mark, color: e.target.value } }); }} className="h-8 w-12 cursor-pointer rounded border border-line-strong" />
          </label>
        </>
      ) : (
        <>
          <button
            type="button"
            onClick={() => {
              void bridge.pickFiles(["png", "jpg", "jpeg"], false).then(([f]) => {
                if (f) set({ mark: { ...mark, path: f } });
              });
            }}
            className="h-9 truncate rounded-lg border border-line-strong px-3 hover:bg-sunken"
          >
            {mark.path ? mark.path.split(/[\\/]/).pop() : t("watermark.choose_image")}
          </button>
          <Field label={t("watermark.image_width")}>
            <input type="range" min={0.05} max={1} step={0.05} value={mark.width} onChange={(e) => { set({ mark: { ...mark, width: Number(e.target.value) } }); }} className="accent-[var(--accent)]" />
            <span className="text-xs text-subtle">{Math.round(mark.width * 100)} %</span>
          </Field>
        </>
      )}
      <Segmented label={t("watermark.placement")} value={value.placement} options={["single", "mosaic"] as const} columns={2} render={(k) => t(`watermark.placement_${k}`)} onChange={(placement) => { set({ placement }); }} />
      {value.placement === "single" && (
        <fieldset>
          <legend className="mb-2 font-semibold">{t("numbers.position")}</legend>
          <div className="grid w-[132px] grid-cols-3 gap-1 rounded-lg border border-line-strong bg-white p-1.5" role="radiogroup" aria-label={t("numbers.position")}>
            {ANCHORS.map((a) => (
              <button key={a} type="button" role="radio" aria-checked={value.position === a} aria-label={t(`numbers.anchor_${a}`)} onClick={() => { set({ position: a }); }} className={`h-9 rounded-md ${value.position === a ? "bg-accent" : "bg-[#EDEDEA] hover:bg-[#DEDED9]"}`} />
            ))}
          </div>
        </fieldset>
      )}
      <Field label={t("watermark.opacity")}>
        <input type="range" min={0.05} max={1} step={0.05} value={value.opacity} onChange={(e) => { set({ opacity: Number(e.target.value) }); }} className="accent-[var(--accent)]" />
        <span className="text-xs text-subtle">{Math.round(value.opacity * 100)} %</span>
      </Field>
      <Field label={t("watermark.rotation")}><NumberInput value={value.rotation} min={-180} max={180} step={15} onChange={(n) => { set({ rotation: n }); }} suffix="°" /></Field>
      <PageSelectionField value={value.pages} onChange={(pages) => { set({ pages }); }} />
      <label className="flex items-start gap-2">
        <input type="checkbox" checked={value.below} onChange={(e) => { set({ below: e.target.checked }); }} className="mt-0.5 size-4" />
        <span>{t("watermark.below")}<span className="block text-xs text-muted">{t("watermark.below_hint")}</span></span>
      </label>
    </div>
  );
}
