import { useState } from "react";
import { useTranslation } from "react-i18next";

import type { OptionsProps } from "../registry";
import { Field, inputSm } from "../shared/controls";

const PERMS = ["print", "print_high", "copy", "modify", "annotate", "forms", "assemble"] as const;
type Perm = (typeof PERMS)[number];

export interface ProtectOptionsValue {
  user_password: string;
  owner_password: string;
  permissions: Record<Perm, boolean>;
}

export const PROTECT_DEFAULTS: ProtectOptionsValue = {
  user_password: "",
  owner_password: "",
  permissions: { print: true, print_high: true, copy: true, modify: true, annotate: true, forms: true, assemble: true },
};

export function ProtectOptions({ value, onChange }: OptionsProps<ProtectOptionsValue>) {
  const { t } = useTranslation();
  const [confirm, setConfirm] = useState("");
  const mismatch = value.user_password !== "" && confirm !== value.user_password;
  return (
    <div className="flex flex-col gap-4 text-[13px]">
      <Field label={t("protect.user_password")} hint={t("protect.user_hint")}>
        <input type="password" autoComplete="new-password" value={value.user_password} onChange={(e) => { onChange({ ...value, user_password: e.target.value }); }} className={inputSm} />
      </Field>
      {value.user_password !== "" && (
        <Field label={t("vault.confirm_password")}>
          <input type="password" autoComplete="new-password" value={confirm} aria-invalid={mismatch} onChange={(e) => { setConfirm(e.target.value); }} className={`${inputSm} ${mismatch ? "border-danger" : ""}`} />
        </Field>
      )}
      <Field label={t("protect.owner_password")} hint={t("protect.owner_hint")}>
        <input type="password" autoComplete="new-password" value={value.owner_password} onChange={(e) => { onChange({ ...value, owner_password: e.target.value }); }} className={inputSm} />
      </Field>
      <fieldset className="flex flex-col gap-1.5">
        <legend className="mb-1.5 font-semibold">{t("protect.permissions")}</legend>
        {PERMS.map((p) => (
          <label key={p} className="flex items-center gap-2">
            <input type="checkbox" checked={value.permissions[p]} onChange={(e) => { onChange({ ...value, permissions: { ...value.permissions, [p]: e.target.checked } }); }} className="size-4" />
            {t(`protect.perm_${p}`)}
          </label>
        ))}
      </fieldset>
      <p className="rounded-lg bg-sunken p-2.5 text-xs text-muted">{t("protect.note")}</p>
      {mismatch && <p className="text-xs text-danger">{t("vault.password_mismatch")}</p>}
    </div>
  );
}

export function UnlockInfo() {
  const { t } = useTranslation();
  return <p className="text-[13px] text-muted">{t("unlock.info")}</p>;
}

export function RepairInfo() {
  const { t } = useTranslation();
  return <p className="text-[13px] text-muted">{t("repair.info")}</p>;
}
