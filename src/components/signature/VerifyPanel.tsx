/**
 * Panneau de vérification des signatures numériques d'un PDF. Vérification
 * hors ligne : intégrité, couverture du fichier, certificat. L'horodatage
 * qualifié et la révocation demandent Internet et ne sont pas faits.
 */
import { useTranslation } from "react-i18next";

import type { SignatureReport } from "@/lib/bridge";

import { Icon, ICONS } from "../Icon";
import { Modal } from "../Modal";

type Verdict = "valid" | "modified" | "invalid" | "error";

export function verdictOf(r: SignatureReport): Verdict {
  if (r.error) return "error";
  if (!r.intact) return "invalid";
  return r.covers_whole_file ? "valid" : "modified";
}

const STYLE: Record<Verdict, string> = {
  valid: "bg-success-soft text-success",
  modified: "bg-warning-soft text-warning",
  invalid: "bg-danger-soft text-danger",
  error: "bg-danger-soft text-danger",
};

function pdfDate(m: string | null, locale: string): string | null {
  const d = m ? /^D:(\d{4})(\d{2})(\d{2})(\d{2})?(\d{2})?/.exec(m) : null;
  if (!d) return m;
  const date = new Date(Date.UTC(Number(d[1]), Number(d[2]) - 1, Number(d[3]), Number(d[4] ?? 0), Number(d[5] ?? 0)));
  return date.toLocaleString(locale);
}

export function VerifyPanel({ open, reports, onClose }: { open: boolean; reports: SignatureReport[] | null; onClose: () => void }) {
  const { t, i18n } = useTranslation();
  return (
    <Modal open={open} title={t("verify.title")} onClose={onClose} width={560}>
      {reports === null ? (
        <p className="text-sm text-muted">…</p>
      ) : reports.length === 0 ? (
        <p className="text-sm text-muted">{t("verify.none")}</p>
      ) : (
        <ul className="flex max-h-[60vh] flex-col gap-3 overflow-y-auto">
          {reports.map((r, i) => {
            const v = verdictOf(r);
            return (
              <li key={i} className="flex flex-col gap-2 rounded-xl border border-line p-3.5 text-[13px]">
                <div className="flex items-center gap-2">
                  <Icon d={ICONS.shield} size={16} />
                  <span className="font-semibold">{r.signer?.common_name ?? r.field}</span>
                  <span className={`ml-auto rounded-full px-2 py-0.5 text-[11px] font-semibold ${STYLE[v]}`}>{t(`verify.${v}`)}</span>
                </div>
                <p className="text-muted">{t(`verify.${v}_body`)}</p>
                <dl className="grid grid-cols-[auto_1fr] gap-x-3 gap-y-1 text-xs">
                  {r.signing_time && (<><dt className="text-subtle">{t("verify.date")}</dt><dd>{pdfDate(r.signing_time, i18n.language)} <span className="text-subtle">({t("verify.declared")})</span></dd></>)}
                  {r.reason && (<><dt className="text-subtle">{t("verify.reason")}</dt><dd>{r.reason}</dd></>)}
                  {r.location && (<><dt className="text-subtle">{t("verify.location")}</dt><dd>{r.location}</dd></>)}
                  {r.signer && (<><dt className="text-subtle">{t("verify.issuer")}</dt><dd className="break-all">{r.signer.issuer}</dd></>)}
                  {r.sub_filter && (<><dt className="text-subtle">{t("verify.format")}</dt><dd>{r.sub_filter === "ETSI.CAdES.detached" ? "PAdES (CAdES détaché)" : r.sub_filter}</dd></>)}
                </dl>
                <div className="flex flex-wrap gap-1.5 text-[11px]">
                  {r.signer?.test_certificate && <span className="rounded-full bg-warning-soft px-2 py-0.5 font-semibold text-warning">{t("cert.badge_test")}</span>}
                  {r.signer?.self_signed && !r.signer.test_certificate && <span className="rounded-full bg-sunken px-2 py-0.5 font-semibold text-muted">{t("cert.badge_self_signed")}</span>}
                  {r.certificate_in_validity === false && <span className="rounded-full bg-danger-soft px-2 py-0.5 font-semibold text-danger">{t("verify.cert_expired")}</span>}
                  <span className="rounded-full bg-sunken px-2 py-0.5 text-muted">{t("verify.trust_unknown")}</span>
                </div>
                {r.error && <p className="text-xs text-danger">{r.error}</p>}
              </li>
            );
          })}
        </ul>
      )}
      <p className="rounded-lg bg-sunken p-3 text-xs leading-relaxed text-muted">{t("verify.offline_note")}</p>
    </Modal>
  );
}
