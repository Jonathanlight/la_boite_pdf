import { useTranslation } from "react-i18next";

import type { OptionsProps } from "../registry";
import { Field, NumberInput, Segmented } from "../shared/controls";

export interface ImagesOptionsValue {
  page_size: "a4" | "letter" | "fit";
  orientation: "auto" | "portrait" | "landscape";
  margin: number;
  single: boolean;
}

export const IMAGES_DEFAULTS: ImagesOptionsValue = { page_size: "a4", orientation: "auto", margin: 20, single: true };

const MM = 72 / 25.4;

export function ImagesOptions({ value, onChange, files }: OptionsProps<ImagesOptionsValue>) {
  const { t } = useTranslation();
  return (
    <div className="flex flex-col gap-4 text-[13px]">
      <p className="text-muted">{t("images.order_hint", { count: files.length })}</p>
      <Segmented label={t("images.page_size")} value={value.page_size} options={["a4", "letter", "fit"] as const} render={(k) => t(`images.size_${k}`)} onChange={(page_size) => { onChange({ ...value, page_size }); }} />
      {value.page_size !== "fit" && (
        <Segmented label={t("images.orientation")} value={value.orientation} options={["auto", "portrait", "landscape"] as const} render={(k) => t(`images.orient_${k}`)} onChange={(orientation) => { onChange({ ...value, orientation }); }} />
      )}
      <Field label={t("images.margin")}>
        <NumberInput value={Math.round(value.margin / MM)} min={0} max={50} onChange={(mm) => { onChange({ ...value, margin: Math.max(0, mm) * MM }); }} suffix="mm" />
      </Field>
      <label className="flex items-center gap-2">
        <input type="checkbox" checked={value.single} onChange={(e) => { onChange({ ...value, single: e.target.checked }); }} className="size-4" />
        {t("images.single")}
      </label>
    </div>
  );
}
