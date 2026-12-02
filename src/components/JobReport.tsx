/** Rapport d'un outil (tailles avant/après, réparations…). */
import { useTranslation } from "react-i18next";

function size(bytes: number, locale: string): string {
  const units = ["o", "Ko", "Mo", "Go"];
  let v = bytes;
  let i = 0;
  while (v >= 1024 && i < units.length - 1) {
    v /= 1024;
    i++;
  }
  return `${v.toLocaleString(locale, { maximumFractionDigits: i > 1 ? 1 : 0 })} ${units[i] ?? ""}`;
}

export function JobReport({ report }: { report: Record<string, unknown> }) {
  const { t, i18n } = useTranslation();
  if (typeof report.size_before === "number" && typeof report.size_after === "number") {
    const pct = typeof report.saved_percent === "number" ? report.saved_percent : 0;
    return (
      <p className="text-xs text-muted">
        {size(report.size_before, i18n.language)} → <strong className="text-ink">{size(report.size_after, i18n.language)}</strong>
        {pct > 0 && <span className="ml-1 font-semibold text-success">−{pct.toLocaleString(i18n.language)} %</span>}
      </p>
    );
  }
  if (typeof report.pages_after === "number") {
    const messages = Array.isArray(report.messages) ? (report.messages as string[]) : [];
    return (
      <div className="flex flex-col gap-1 text-xs text-muted">
        <p>
          {report.was_readable === true ? t("repair.was_fine") : t("repair.repaired")} · {t("files.pages", { count: report.pages_after })}
          {typeof report.pages_before === "number" && report.pages_before !== report.pages_after && ` (${t("repair.before", { count: report.pages_before })})`}
        </p>
        {messages.length > 0 && (
          <details>
            <summary className="cursor-pointer">{t("repair.details", { count: messages.length })}</summary>
            <ul className="mt-1 max-h-32 list-disc overflow-y-auto pl-4">
              {messages.map((m, i) => <li key={i}>{m}</li>)}
            </ul>
          </details>
        )}
      </div>
    );
  }
  return null;
}
