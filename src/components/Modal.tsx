import { useEffect, useId, useRef, type ReactNode } from "react";
import { useTranslation } from "react-i18next";

import { Icon, ICONS } from "./Icon";

/** Fenêtre modale native : focus piégé, Échap et arrière-plan inerte. */
export function Modal({
  open,
  title,
  onClose,
  children,
  width = 440,
}: {
  open: boolean;
  title: string;
  onClose: () => void;
  children: ReactNode;
  width?: number;
}) {
  const { t } = useTranslation();
  const ref = useRef<HTMLDialogElement>(null);
  const titleId = useId();

  useEffect(() => {
    const d = ref.current;
    if (!d) return;
    if (open && !d.open) d.showModal();
    if (!open && d.open) d.close();
  }, [open]);

  return (
    <dialog
      ref={ref}
      aria-labelledby={titleId}
      onCancel={(e) => {
        e.preventDefault();
        onClose();
      }}
      style={{ width }}
      className="m-auto max-w-[calc(100vw-48px)] rounded-2xl border border-line bg-surface p-0 text-ink shadow-[0_24px_64px_rgb(0_0_0/0.28)] backdrop:bg-black/40"
    >
      {open && (
        <div className="flex flex-col gap-4 p-6">
          <div className="flex items-center">
            <h2 id={titleId} className="text-lg font-bold">{title}</h2>
            <button type="button" aria-label={t("viewer.close")} onClick={onClose} className="ml-auto flex size-9 items-center justify-center rounded-lg hover:bg-sunken">
              <Icon d={ICONS.close} />
            </button>
          </div>
          {children}
        </div>
      )}
    </dialog>
  );
}

export const inputClass =
  "h-10 rounded-[10px] border border-line-strong bg-surface px-3 text-sm font-normal outline-none focus:border-accent";
export const primaryClass =
  "h-10 rounded-[10px] bg-accent px-5 text-sm font-semibold text-on-accent hover:bg-accent-hover disabled:opacity-40";
export const secondaryClass =
  "h-10 rounded-[10px] border border-line-strong bg-surface px-4 text-sm font-medium hover:bg-sunken disabled:opacity-40";
