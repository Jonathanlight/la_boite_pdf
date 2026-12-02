import { useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";

import { baseName } from "@/stores/ui";
import { usePasswords } from "@/stores/passwords";

import { Icon, ICONS } from "./Icon";

/** Modale native (<dialog>) : piège du focus et Échap gérés par le navigateur. */
export function PasswordDialog() {
  const { t } = useTranslation();
  const { pending, answer } = usePasswords();
  const current = pending[0];
  const dialog = useRef<HTMLDialogElement>(null);
  const [value, setValue] = useState("");

  useEffect(() => {
    const d = dialog.current;
    if (!d) return;
    if (current && !d.open) d.showModal();
    if (!current && d.open) d.close();
    setValue("");
  }, [current]);

  return (
    <dialog
      ref={dialog}
      aria-labelledby="password-title"
      onCancel={(e) => {
        e.preventDefault();
        answer(null);
      }}
      className="m-auto w-[420px] rounded-2xl border border-line bg-surface p-0 text-ink shadow-[0_24px_64px_rgb(0_0_0/0.3)] backdrop:bg-black/40"
    >
      {current && (
        <form
          className="flex flex-col gap-4 p-6"
          onSubmit={(e) => {
            e.preventDefault();
            const v = value;
            setValue("");
            answer(v);
          }}
        >
          <div className="flex items-center gap-3">
            <span className="flex size-10 items-center justify-center rounded-xl bg-accent-soft text-accent-text">
              <Icon d={ICONS.lock} size={20} />
            </span>
            <h2 id="password-title" className="text-lg font-bold">{t("password.title")}</h2>
          </div>
          <p className="text-sm text-muted">{t("password.body", { name: baseName(current.path) })}</p>
          <label className="flex flex-col gap-1.5 text-[13px] font-semibold">
            {t("password.label")}
            <input
              type="password"
              autoFocus
              autoComplete="off"
              value={value}
              onChange={(e) => {
                setValue(e.target.value);
              }}
              aria-invalid={current.wrong}
              aria-describedby={current.wrong ? "password-error" : undefined}
              className={`h-10 rounded-[10px] border bg-surface px-3 text-[15px] font-normal outline-none focus:border-accent ${
                current.wrong ? "border-danger" : "border-line-strong"
              }`}
            />
          </label>
          {current.wrong && (
            <p id="password-error" role="alert" className="-mt-2 text-xs font-medium text-danger">
              {t("password.wrong")}
            </p>
          )}
          <p className="text-xs text-subtle">{t("password.note")}</p>
          <div className="flex justify-end gap-2">
            <button
              type="button"
              onClick={() => {
                answer(null);
              }}
              className="h-10 rounded-[10px] px-4 text-sm font-medium text-muted hover:bg-sunken"
            >
              {t("password.cancel")}
            </button>
            <button
              type="submit"
              disabled={value.length === 0}
              className="h-10 rounded-[10px] bg-accent px-4 text-sm font-semibold text-on-accent hover:bg-accent-hover disabled:opacity-50"
            >
              {t("password.submit")}
            </button>
          </div>
        </form>
      )}
    </dialog>
  );
}
