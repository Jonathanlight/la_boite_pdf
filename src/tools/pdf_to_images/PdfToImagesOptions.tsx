import { useTranslation } from "react-i18next";

import { Field, NumberInput, PageSelectionField, Segmented, type PageSelection } from "../shared/controls";

export interface PdfToImagesValue {
  mode: "render" | "extract";
  format: "png" | "jpg";
  dpi: number;
  quality: number;
  pages: PageSelection;
}

export const PDF_TO_IMAGES_DEFAULTS: PdfToImagesValue = { mode: "render", format: "png", dpi: 150, quality: 90, pages: { kind: "all" } };

export function PdfToImagesOptions({ value, onChange }: { value: PdfToImagesValue; onChange: (v: PdfToImagesValue) => void }) {
  const { t } = useTranslation();
  return (
    <div className="flex flex-col gap-5">
      <Segmented label={t("pdf_images.mode")} value={value.mode} options={["render", "extract"] as const} columns={2} render={(m) => t(`pdf_images.mode_${m}`)} onChange={(mode) => { onChange({ ...value, mode }); }} />
      <Segmented label={t("pdf_images.format")} value={value.format} options={["png", "jpg"] as const} columns={2} render={(f) => f.toUpperCase()} onChange={(format) => { onChange({ ...value, format }); }} />
      {value.mode === "render" && (
        <Field label={t("pdf_images.dpi")} hint={t("pdf_images.dpi_hint")}>
          <NumberInput value={value.dpi} min={36} max={600} step={10} suffix="ppp" onChange={(dpi) => { onChange({ ...value, dpi }); }} />
        </Field>
      )}
      {value.format === "jpg" && (
        <Field label={t("pdf_images.quality")}>
          <NumberInput value={value.quality} min={1} max={100} onChange={(quality) => { onChange({ ...value, quality }); }} />
        </Field>
      )}
      <PageSelectionField value={value.pages} onChange={(pages) => { onChange({ ...value, pages }); }} />
      <p className="rounded-[10px] bg-sunken p-3 text-xs leading-relaxed text-muted">{t(`pdf_images.note_${value.mode}`)}</p>
    </div>
  );
}
