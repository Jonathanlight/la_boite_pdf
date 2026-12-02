import { useCallback, useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";

import type { ItemKind, ItemMeta } from "@/lib/bridge";
import { isErrorPayload } from "@/lib/bridge";
import { useVault } from "@/stores/vault";

import { Icon, ICONS } from "../Icon";
import { DrawPad } from "./DrawPad";
import { ImportPad } from "./ImportPad";
import { TypePad } from "./TypePad";

type Tab = "draw" | "type" | "import";

export const INKS = [
  { id: "black", color: "#17181C" },
  { id: "blue", color: "#2440C9" },
] as const;

const KINDS: ItemKind[] = ["signature", "initials", "stamp"];
const SIGNER_KEY = "laboitepdf.signerName";

export function signerName(): string {
  try {
    return localStorage.getItem(SIGNER_KEY) ?? "";
  } catch {
    return "";
  }
}

/** Fenêtre « Créer une signature » : dessiner, taper ou importer. */
export function SignatureCreator({ open, onClose, onCreated }: {
  open: boolean;
  onClose: () => void;
  onCreated?: (meta: ItemMeta) => void;
}) {
  const { t } = useTranslation();
  const add = useVault((s) => s.add);
  const dialog = useRef<HTMLDialogElement>(null);
  const [tab, setTab] = useState<Tab>("draw");
  const [svg, setSvg] = useState<string | null>(null);
  const [name, setName] = useState("");
  const [kind, setKind] = useState<ItemKind>("signature");
  const [ink, setInk] = useState<string>(INKS[1].color);
  const [favorite, setFavorite] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [saving, setSaving] = useState(false);

  useEffect(() => {
    const d = dialog.current;
    if (!d) return;
    if (open && !d.open) {
      d.showModal();
      setSvg(null);
      setError(null);
      setName("");
    }
    if (!open && d.open) d.close();
  }, [open]);

  const onSvg = useCallback((s: string | null) => {
    setSvg(s);
  }, []);
  const onTyped = useCallback((s: string | null, typed: string) => {
    setSvg(s);
    setName((n) => n || typed);
    try {
      if (typed) localStorage.setItem(SIGNER_KEY, typed);
    } catch {
      // Le nom ne sera pas prérempli la prochaine fois.
    }
  }, []);

  const save = async () => {
    if (!svg) return;
    setSaving(true);
    setError(null);
    try {
      const meta = await add({ kind, name: name.trim() || t(`sig.kind_${kind}`), svg, ink, favorite });
      onCreated?.(meta);
      onClose();
    } catch (e) {
      setError(isErrorPayload(e) ? t(`errors.${e.code}`, { defaultValue: e.message }) : String(e));
    } finally {
      setSaving(false);
    }
  };

  return (
    <dialog
      ref={dialog}
      aria-labelledby="sig-create-title"
      onCancel={(e) => {
        e.preventDefault();
        onClose();
      }}
      className="m-auto w-[760px] max-w-[calc(100vw-48px)] rounded-[18px] border border-line bg-surface p-0 text-ink shadow-[0_24px_64px_rgb(0_0_0/0.28)] backdrop:bg-black/40"
    >
      {open && (
        <div className="flex flex-col gap-4 p-6">
          <div className="flex items-center">
            <h2 id="sig-create-title" className="text-lg font-bold">{t("sig.create_title")}</h2>
            <button type="button" aria-label={t("viewer.close")} onClick={onClose} className="ml-auto flex size-9 items-center justify-center rounded-lg hover:bg-sunken">
              <Icon d={ICONS.close} />
            </button>
          </div>

          <div role="tablist" aria-label={t("sig.mode")} className="flex w-fit gap-1 rounded-[10px] bg-sunken p-1">
            {(["draw", "type", "import"] as const).map((k) => (
              <button
                key={k}
                type="button"
                role="tab"
                aria-selected={tab === k}
                onClick={() => {
                  setTab(k);
                  setSvg(null);
                }}
                className={`h-[34px] rounded-[7px] px-4 text-sm transition-colors ${tab === k ? "bg-surface font-semibold shadow-card" : "text-muted hover:text-ink"}`}
              >
                {t(`sig.tab_${k}`)}
              </button>
            ))}
          </div>

          <div role="tabpanel">
            {tab === "draw" && <DrawPad color={ink} onChange={onSvg} />}
            {tab === "type" && <TypePad color={ink} initialName={signerName()} onChange={onTyped} />}
            {tab === "import" && <ImportPad color={ink} onChange={onSvg} />}
          </div>

          <div className="flex flex-wrap items-end gap-4 border-t border-line pt-4 text-[13px]">
            <label className="flex flex-col gap-1 font-semibold">
              {t("sig.name")}
              <input
                value={name}
                maxLength={80}
                placeholder={t(`sig.kind_${kind}`)}
                onChange={(e) => {
                  setName(e.target.value);
                }}
                className="h-9 w-48 rounded-lg border border-line-strong bg-surface px-2.5 font-normal outline-none focus:border-accent"
              />
            </label>
            <label className="flex flex-col gap-1 font-semibold">
              {t("sig.kind")}
              <select
                value={kind}
                onChange={(e) => {
                  setKind(e.target.value as ItemKind);
                }}
                className="h-9 rounded-lg border border-line-strong bg-surface px-2 font-normal"
              >
                {KINDS.map((k) => (
                  <option key={k} value={k}>{t(`sig.kind_${k}`)}</option>
                ))}
              </select>
            </label>
            <InkPicker value={ink} onChange={setInk} />
            <label className="flex h-9 items-center gap-2">
              <input
                type="checkbox"
                checked={favorite}
                onChange={(e) => {
                  setFavorite(e.target.checked);
                }}
                className="size-4 accent-[var(--accent)]"
              />
              {t("sig.favorite")}
            </label>
            <button
              type="button"
              disabled={!svg || saving}
              onClick={() => void save()}
              className="ml-auto h-10 rounded-[10px] bg-accent px-5 text-sm font-semibold text-on-accent hover:bg-accent-hover disabled:opacity-40"
            >
              {t("sig.add_to_library")}
            </button>
          </div>
          {error && <p role="alert" className="text-xs text-danger">{error}</p>}
        </div>
      )}
    </dialog>
  );
}

/** Encre : noir, bleu ou couleur personnalisée. */
export function InkPicker({ value, onChange, compact = false }: { value: string; onChange: (c: string) => void; compact?: boolean }) {
  const { t } = useTranslation();
  const custom = !INKS.some((i) => i.color.toLowerCase() === value.toLowerCase());
  return (
    <div role="group" aria-label={t("sig.ink")} className="flex items-center gap-2">
      {!compact && <span className="font-semibold">{t("sig.ink")}</span>}
      {INKS.map((i) => (
        <button
          key={i.id}
          type="button"
          aria-label={t(`sig.ink_${i.id}`)}
          aria-pressed={value.toLowerCase() === i.color.toLowerCase()}
          onClick={() => {
            onChange(i.color);
          }}
          className={`size-[22px] rounded-full border-2 ${value.toLowerCase() === i.color.toLowerCase() ? "border-ink ring-2 ring-inset ring-surface" : "border-line-strong"}`}
          style={{ background: i.color }}
        />
      ))}
      <label
        className={`relative flex size-[22px] cursor-pointer items-center justify-center overflow-hidden rounded-full border-2 ${custom ? "border-ink" : "border-dashed border-line-strong"}`}
        style={custom ? { background: value } : undefined}
        title={t("sig.ink_custom")}
      >
        <span className="sr-only">{t("sig.ink_custom")}</span>
        <input
          type="color"
          value={value}
          onChange={(e) => {
            onChange(e.target.value.toUpperCase());
          }}
          className="absolute inset-0 cursor-pointer opacity-0"
        />
      </label>
    </div>
  );
}
