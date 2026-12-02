import { useTranslation } from "react-i18next";

import { Segmented } from "../shared/controls";

export interface PdfaValue {
  level: "1b" | "2b" | "3b";
}

export const PDFA_DEFAULTS: PdfaValue = { level: "2b" };

export function PdfaOptions({ value, onChange }: { value: PdfaValue; onChange: (v: PdfaValue) => void }) {
  const { t } = useTranslation();
  return (
    <div className="flex flex-col gap-5">
      <Segmented label={t("pdfa.level")} value={value.level} options={["1b", "2b", "3b"] as const} render={(l) => `PDF/A-${l}`} onChange={(level) => { onChange({ level }); }} />
      <p className="text-xs leading-relaxed text-muted">{t(`pdfa.hint_${value.level}`)}</p>
      <div className="rounded-[10px] bg-sunken p-3 text-xs leading-relaxed text-muted">
        <p className="mb-1.5 font-semibold text-ink">{t("pdfa.what_title")}</p>
        <p>{t("pdfa.what_body")}</p>
        <p className="mt-1.5">{t("pdfa.limits")}</p>
      </div>
    </div>
  );
}
