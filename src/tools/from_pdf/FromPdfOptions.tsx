import { useTranslation } from "react-i18next";

export interface FromPdfValue {
  ocr: boolean;
  languages: string[];
}

export const FROM_PDF_DEFAULTS: FromPdfValue = { ocr: true, languages: ["fra", "eng"] };

/** Options communes à PDF → Markdown, Word, PowerPoint et Excel. */
export function FromPdfOptions({ value, onChange, format }: { value: FromPdfValue; onChange: (v: FromPdfValue) => void; format: "markdown" | "word" | "powerpoint" | "excel" }) {
  const { t } = useTranslation();
  return (
    <div className="flex flex-col gap-5">
      <label className="flex items-start gap-2 text-[13px]">
        <input type="checkbox" checked={value.ocr} onChange={(e) => { onChange({ ...value, ocr: e.target.checked }); }} className="mt-0.5 size-4" />
        <span>
          {t("from_pdf.ocr")}
          <span className="block text-xs text-muted">{t("from_pdf.ocr_hint")}</span>
        </span>
      </label>
      <div className="rounded-[10px] bg-sunken p-3 text-xs leading-relaxed text-muted">
        <p className="mb-1.5 font-semibold text-ink">{t(`from_pdf.what_${format}`)}</p>
        <p>{t("from_pdf.fidelity")}</p>
      </div>
    </div>
  );
}

export const MarkdownOptions = (p: { value: FromPdfValue; onChange: (v: FromPdfValue) => void }) => <FromPdfOptions {...p} format="markdown" />;
export const WordOptions = (p: { value: FromPdfValue; onChange: (v: FromPdfValue) => void }) => <FromPdfOptions {...p} format="word" />;
export const PowerPointOptions = (p: { value: FromPdfValue; onChange: (v: FromPdfValue) => void }) => <FromPdfOptions {...p} format="powerpoint" />;
export const ExcelOptions = (p: { value: FromPdfValue; onChange: (v: FromPdfValue) => void }) => <FromPdfOptions {...p} format="excel" />;
