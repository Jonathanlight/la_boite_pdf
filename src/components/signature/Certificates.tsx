/**
 * Certificats de la bibliothèque : import PKCS#12, certificat de test,
 * liste. Le mot de passe d'un certificat n'est jamais conservé.
 */
import { useState } from "react";
import { useTranslation } from "react-i18next";

import { bridge, isErrorPayload, type CertificateInfo, type ItemMeta } from "@/lib/bridge";
import { useVault } from "@/stores/vault";

import { Icon, ICONS } from "../Icon";
import { inputClass, Modal, primaryClass, secondaryClass } from "../Modal";
import { signerName } from "./SignatureCreator";

export function certInfo(item: ItemMeta): Partial<CertificateInfo> {
  return item.attrs as Partial<CertificateInfo>;
}

function shortDate(asn1: string | undefined, locale: string): string {
  if (!asn1) return "?";
  const d = new Date(asn1);
  return Number.isNaN(d.getTime()) ? asn1 : d.toLocaleDateString(locale);
}

export function CertBadge({ item }: { item: ItemMeta }) {
  const { t } = useTranslation();
  const info = certInfo(item);
  if (info.test_certificate) {
    return <span className="rounded-full bg-warning-soft px-2 py-0.5 text-[11px] font-semibold text-warning">{t("cert.badge_test")}</span>;
  }
  if (info.self_signed) {
    return <span className="rounded-full bg-sunken px-2 py-0.5 text-[11px] font-semibold text-muted">{t("cert.badge_self_signed")}</span>;
  }
  return null;
}

export function Certificates() {
  const { t, i18n } = useTranslation();
  const { items, refresh, remove } = useVault();
  const certs = items.filter((m) => m.kind === "certificate");
  const [dialog, setDialog] = useState<"import" | "create" | null>(null);
  const [path, setPath] = useState<string | null>(null);
  const [name, setName] = useState(signerName());
  const [pw, setPw] = useState("");
  const [pw2, setPw2] = useState("");
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [confirm, setConfirm] = useState<string | null>(null);

  const open = (kind: "import" | "create") => {
    setDialog(kind);
    setPath(null);
    setPw("");
    setPw2("");
    setError(null);
  };

  const run = async () => {
    setBusy(true);
    setError(null);
    try {
      if (dialog === "import") {
        if (!path) return;
        await bridge.certImport(path, pw);
      } else {
        if (pw !== pw2) {
          setError(t("vault.password_mismatch"));
          return;
        }
        await bridge.certCreateTest(name, pw);
      }
      setPw("");
      setPw2("");
      await refresh();
      setDialog(null);
    } catch (e) {
      setError(isErrorPayload(e) ? t(`errors.${e.code}`, { defaultValue: e.message }) : String(e));
    } finally {
      setBusy(false);
    }
  };

  return (
    <section className="flex flex-col gap-3">
      <div className="flex flex-wrap items-center gap-2">
        <h2 className="text-lg font-bold">{t("cert.title")}</h2>
        <div className="ml-auto flex gap-2">
          <button type="button" onClick={() => { open("create"); }} className={secondaryClass}>{t("cert.create_test")}</button>
          <button type="button" onClick={() => { open("import"); }} className={secondaryClass}>{t("cert.import")}</button>
        </div>
      </div>
      <p className="max-w-3xl text-sm text-muted">{t("cert.intro")}</p>
      {certs.length === 0 ? (
        <p className="rounded-xl border border-dashed border-line-strong px-4 py-6 text-center text-sm text-muted">{t("cert.empty")}</p>
      ) : (
        <ul className="flex flex-col divide-y divide-line rounded-xl border border-line bg-surface">
          {certs.map((c) => {
            const info = certInfo(c);
            return (
              <li key={c.id} className="flex flex-wrap items-center gap-3 px-4 py-3 text-sm">
                <Icon d={ICONS.shield} className="text-accent-text" />
                <div className="flex min-w-0 flex-col">
                  <span className="flex items-center gap-2 font-semibold">{info.common_name ?? c.name} <CertBadge item={c} /></span>
                  <span className="truncate text-xs text-muted" title={info.issuer}>
                    {t("cert.issuer")} : {info.issuer} · {t("cert.valid_until", { date: shortDate(info.not_after, i18n.language) })}
                  </span>
                </div>
                {confirm === c.id ? (
                  <span className="ml-auto flex items-center gap-2 text-xs">
                    <span className="text-danger">{t("vault.delete_confirm")}</span>
                    <button type="button" onClick={() => void remove(c.id)} className="rounded-md bg-danger px-2.5 py-1 font-semibold text-surface">{t("vault.delete")}</button>
                    <button type="button" onClick={() => { setConfirm(null); }} className="px-2 py-1">{t("password.cancel_short")}</button>
                  </span>
                ) : (
                  <button type="button" onClick={() => { setConfirm(c.id); }} className="ml-auto text-xs text-danger hover:underline">{t("vault.delete")}</button>
                )}
              </li>
            );
          })}
        </ul>
      )}

      <Modal open={dialog !== null} title={dialog === "import" ? t("cert.import_title") : t("cert.create_title")} onClose={() => { setDialog(null); }}>
        {dialog === "import" ? (
          <>
            <p className="text-sm text-muted">{t("cert.import_body")}</p>
            <button
              type="button"
              onClick={() => {
                void bridge.pickFiles(["p12", "pfx"], false).then(([f]) => {
                  if (f) setPath(f);
                });
              }}
              className={secondaryClass}
            >
              {path ? path.split(/[\\/]/).pop() : t("cert.choose_file")}
            </button>
            <input type="password" autoComplete="off" placeholder={t("cert.file_password")} aria-label={t("cert.file_password")} value={pw} onChange={(e) => { setPw(e.target.value); }} className={inputClass} />
          </>
        ) : (
          <>
            <p className="rounded-lg bg-warning-soft p-3 text-xs text-warning">{t("cert.test_warning")}</p>
            <label className="flex flex-col gap-1 text-[13px] font-semibold">
              {t("cert.holder_name")}
              <input value={name} maxLength={64} onChange={(e) => { setName(e.target.value); }} className={inputClass} />
            </label>
            <input type="password" autoComplete="new-password" placeholder={t("vault.new_password")} aria-label={t("vault.new_password")} value={pw} onChange={(e) => { setPw(e.target.value); }} className={inputClass} />
            <input type="password" autoComplete="new-password" placeholder={t("vault.confirm_password")} aria-label={t("vault.confirm_password")} value={pw2} onChange={(e) => { setPw2(e.target.value); }} className={inputClass} />
          </>
        )}
        <p className="text-xs text-subtle">{t("cert.password_note")}</p>
        {error && <p role="alert" className="text-xs text-danger">{error}</p>}
        <div className="flex justify-end gap-2">
          <button type="button" onClick={() => { setDialog(null); }} className={secondaryClass}>{t("password.cancel_short")}</button>
          <button
            type="button"
            disabled={busy || (dialog === "import" ? !path || pw.length === 0 : pw.length < 6 || !name.trim())}
            onClick={() => void run()}
            className={primaryClass}
          >
            {busy ? "…" : dialog === "import" ? t("cert.import_action") : t("cert.create_action")}
          </button>
        </div>
      </Modal>
    </section>
  );
}
