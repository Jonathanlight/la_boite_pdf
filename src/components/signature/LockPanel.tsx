import { useState } from "react";
import { useTranslation } from "react-i18next";

import { isErrorPayload } from "@/lib/bridge";
import { useVault } from "@/stores/vault";

import { Icon, ICONS } from "../Icon";

/** Bibliothèque verrouillée : mot de passe, ou Touch ID / Windows Hello. */
export function LockPanel({ compact = false }: { compact?: boolean }) {
  const { t } = useTranslation();
  const { status, unlock } = useVault();
  const [password, setPassword] = useState("");
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

  const run = async (pw?: string) => {
    setBusy(true);
    setError(null);
    try {
      await unlock(pw);
      setPassword("");
    } catch (e) {
      setError(isErrorPayload(e) ? t(`errors.${e.code}`, { defaultValue: e.message }) : String(e));
    } finally {
      setBusy(false);
    }
  };

  const biometric = status?.mode === "biometric" && status.biometric_available;

  return (
    <div className={`flex flex-col items-center gap-3 text-center ${compact ? "py-4" : "py-16"}`}>
      <span className="flex size-12 items-center justify-center rounded-2xl bg-accent-soft text-accent-text">
        <Icon d={ICONS.lock} size={22} />
      </span>
      <p className="font-semibold">{t("vault.locked_title")}</p>
      <p className="max-w-xs text-xs text-muted">{t("vault.locked_body")}</p>
      {biometric && (
        <button
          type="button"
          disabled={busy}
          onClick={() => void run()}
          className="h-10 rounded-[10px] bg-accent px-5 text-sm font-semibold text-on-accent hover:bg-accent-hover disabled:opacity-50"
        >
          {t("vault.unlock_biometric")}
        </button>
      )}
      <form
        className="flex w-full max-w-xs flex-col gap-2"
        onSubmit={(e) => {
          e.preventDefault();
          void run(password);
        }}
      >
        <label className="sr-only" htmlFor="vault-password">{t("vault.password")}</label>
        <input
          id="vault-password"
          type="password"
          autoComplete="off"
          placeholder={t("vault.password")}
          value={password}
          onChange={(e) => {
            setPassword(e.target.value);
          }}
          className="h-10 rounded-[10px] border border-line-strong bg-surface px-3 text-sm outline-none focus:border-accent"
        />
        <button
          type="submit"
          disabled={busy || password.length === 0}
          className={`h-10 rounded-[10px] text-sm font-semibold disabled:opacity-50 ${biometric ? "border border-line-strong hover:bg-sunken" : "bg-accent text-on-accent hover:bg-accent-hover"}`}
        >
          {t("vault.unlock")}
        </button>
      </form>
      {error && <p role="alert" className="text-xs text-danger">{error}</p>}
    </div>
  );
}
