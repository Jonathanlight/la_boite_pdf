/**
 * Bibliothèque de signatures : cartes, renommer, dupliquer, supprimer,
 * réordonner, favoris ; verrouillage, export et import chiffrés.
 */
import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";

import { Icon, ICONS } from "@/components/Icon";
import { inputClass, Modal, primaryClass, secondaryClass } from "@/components/Modal";
import { Certificates } from "@/components/signature/Certificates";
import { LockPanel } from "@/components/signature/LockPanel";
import { SignatureCreator } from "@/components/signature/SignatureCreator";
import { SignatureThumb } from "@/components/signature/SignatureThumb";
import { bridge, isErrorPayload, type ItemMeta, type LockMode } from "@/lib/bridge";
import { useVault } from "@/stores/vault";

function useErrorText() {
  const { t } = useTranslation();
  return (e: unknown) => (isErrorPayload(e) ? t(`errors.${e.code}`, { defaultValue: e.message }) : String(e));
}

function formatDate(seconds: number | null, locale: string): string | null {
  if (!seconds) return null;
  return new Date(seconds * 1000).toLocaleDateString(locale, { day: "numeric", month: "short", year: "numeric" });
}

function Card({ item, index, count, onMove }: { item: ItemMeta; index: number; count: number; onMove: (from: number, to: number) => void }) {
  const { t, i18n } = useTranslation();
  const { update, duplicate, remove } = useVault();
  const [renaming, setRenaming] = useState(false);
  const [name, setName] = useState(item.name);
  const [confirmDelete, setConfirmDelete] = useState(false);
  const ink = item.attrs.ink ?? "#17181C";
  const used = formatDate(item.last_used_at, i18n.language);

  return (
    <li
      draggable
      onDragStart={(e) => {
        e.dataTransfer.setData("text/x-lbp-index", String(index));
      }}
      onDragOver={(e) => {
        e.preventDefault();
      }}
      onDrop={(e) => {
        const from = Number(e.dataTransfer.getData("text/x-lbp-index"));
        if (Number.isInteger(from)) onMove(from, index);
      }}
      className="animate-in group flex flex-col overflow-hidden rounded-[14px] border border-line bg-surface"
    >
      <div className="relative flex h-24 items-center justify-center border-b border-line bg-white px-4">
        <SignatureThumb id={item.id} color={ink} className="max-h-[72px] max-w-full" />
        <button
          type="button"
          aria-pressed={item.favorite}
          aria-label={t("sig.favorite")}
          onClick={() => void update(item.id, { favorite: !item.favorite })}
          className={`absolute top-2 right-2 flex size-8 items-center justify-center rounded-full ${item.favorite ? "text-[#E8A24A]" : "text-[#B4B6BD] opacity-0 group-hover:opacity-100 focus-visible:opacity-100"}`}
        >
          <svg width="16" height="16" viewBox="0 0 24 24" fill={item.favorite ? "currentColor" : "none"} stroke="currentColor" strokeWidth="2" aria-hidden="true">
            <path d="M12 3l2.8 5.8 6.2.9-4.5 4.4 1 6.3L12 17.5 6.5 20.4l1-6.3L3 9.7l6.2-.9z" />
          </svg>
        </button>
      </div>
      <div className="flex flex-col gap-1 px-3.5 py-3">
        {renaming ? (
          <form
            onSubmit={(e) => {
              e.preventDefault();
              setRenaming(false);
              if (name.trim() && name !== item.name) void update(item.id, { name });
            }}
          >
            <input
              autoFocus
              value={name}
              maxLength={80}
              aria-label={t("vault.rename")}
              onChange={(e) => {
                setName(e.target.value);
              }}
              onBlur={() => {
                setRenaming(false);
                if (name.trim() && name !== item.name) void update(item.id, { name });
              }}
              className="h-7 w-full rounded-md border border-accent bg-surface px-1.5 text-sm font-semibold outline-none"
            />
          </form>
        ) : (
          <span className="truncate text-sm font-semibold">{item.name}</span>
        )}
        <span className="text-xs text-muted">
          {t(`sig.kind_${item.kind}`)} · {used ? t("vault.used_on", { date: used }) : t("vault.never_used")}
        </span>
        <span className="text-[11px] text-subtle">{t("vault.created_on", { date: formatDate(item.created_at, i18n.language) })}</span>
        {confirmDelete ? (
          <div className="mt-1 flex flex-col gap-1.5 rounded-lg bg-danger-soft p-2">
            <p className="text-xs text-danger">{t("vault.delete_confirm")}</p>
            <div className="flex gap-2">
              <button type="button" onClick={() => void remove(item.id)} className="h-7 rounded-md bg-danger px-2.5 text-xs font-semibold text-surface">
                {t("vault.delete")}
              </button>
              <button type="button" onClick={() => { setConfirmDelete(false); }} className="h-7 rounded-md px-2.5 text-xs">
                {t("password.cancel_short")}
              </button>
            </div>
          </div>
        ) : (
          <div className="mt-1 flex flex-wrap gap-x-3 gap-y-1 text-xs">
            <button type="button" onClick={() => { setName(item.name); setRenaming(true); }} className="text-accent-text hover:underline">{t("vault.rename")}</button>
            <button type="button" onClick={() => void duplicate(item.id, t("vault.copy_suffix"))} className="text-accent-text hover:underline">{t("vault.duplicate")}</button>
            <button type="button" onClick={() => { setConfirmDelete(true); }} className="text-danger hover:underline">{t("vault.delete")}</button>
            <span className="ml-auto flex gap-1">
              <button type="button" aria-label={t("vault.move_left")} disabled={index === 0} onClick={() => { onMove(index, index - 1); }} className="disabled:opacity-30">←</button>
              <button type="button" aria-label={t("vault.move_right")} disabled={index === count - 1} onClick={() => { onMove(index, index + 1); }} className="disabled:opacity-30">→</button>
            </span>
          </div>
        )}
      </div>
    </li>
  );
}

function SecurityDialog({ open, onClose }: { open: boolean; onClose: () => void }) {
  const { t } = useTranslation();
  const errorText = useErrorText();
  const { status, refresh } = useVault();
  const [mode, setMode] = useState<LockMode>(status?.mode ?? "none");
  const [pw, setPw] = useState("");
  const [pw2, setPw2] = useState("");
  const [minutes, setMinutes] = useState(status?.auto_lock_minutes || 10);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

  const needsPassword = mode !== "none" && mode !== status?.mode;
  const save = async () => {
    if (needsPassword && pw !== pw2) {
      setError(t("vault.password_mismatch"));
      return;
    }
    setBusy(true);
    try {
      await bridge.vaultSetLock(mode, pw || null, mode === "none" ? 0 : minutes);
      await refresh();
      onClose();
    } catch (e) {
      setError(errorText(e));
    } finally {
      setBusy(false);
    }
  };

  const modes: LockMode[] = status?.biometric_available ? ["none", "password", "biometric"] : ["none", "password"];
  return (
    <Modal open={open} title={t("vault.security")} onClose={onClose}>
      <fieldset className="flex flex-col gap-2">
        <legend className="mb-2 text-[13px] font-semibold">{t("vault.lock_mode")}</legend>
        {modes.map((m) => (
          <label key={m} className={`flex cursor-pointer gap-3 rounded-xl border p-3 text-sm ${mode === m ? "border-accent bg-accent-soft" : "border-line"}`}>
            <input type="radio" name="lock-mode" checked={mode === m} onChange={() => { setMode(m); }} className="mt-0.5 accent-[var(--accent)]" />
            <span className="flex flex-col gap-0.5">
              <span className="font-semibold">{t(`vault.mode_${m}`)}</span>
              <span className="text-xs text-muted">{t(`vault.mode_${m}_hint`)}</span>
            </span>
          </label>
        ))}
      </fieldset>
      {mode !== "none" && (
        <>
          {(needsPassword || mode === status?.mode) && (
            <div className="flex flex-col gap-2">
              <input type="password" autoComplete="new-password" placeholder={mode === status?.mode ? t("vault.new_password_optional") : t("vault.new_password")} value={pw} onChange={(e) => { setPw(e.target.value); }} className={inputClass} aria-label={t("vault.new_password")} />
              {pw && <input type="password" autoComplete="new-password" placeholder={t("vault.confirm_password")} value={pw2} onChange={(e) => { setPw2(e.target.value); }} className={inputClass} aria-label={t("vault.confirm_password")} />}
            </div>
          )}
          <label className="flex items-center gap-2 text-sm">
            {t("vault.auto_lock")}
            <select value={minutes} onChange={(e) => { setMinutes(Number(e.target.value)); }} className="h-9 rounded-lg border border-line-strong bg-surface px-2">
              {[0, 1, 5, 10, 30, 60].map((m) => (
                <option key={m} value={m}>{m === 0 ? t("vault.never") : t("vault.minutes", { count: m })}</option>
              ))}
            </select>
          </label>
        </>
      )}
      {error && <p role="alert" className="text-xs text-danger">{error}</p>}
      <div className="flex justify-end gap-2">
        <button type="button" onClick={onClose} className={secondaryClass}>{t("password.cancel_short")}</button>
        <button type="button" disabled={busy || (needsPassword && pw.length < 6)} onClick={() => void save()} className={primaryClass}>{t("vault.save")}</button>
      </div>
    </Modal>
  );
}

function TransferDialog({ kind, onClose }: { kind: "export" | "import" | null; onClose: () => void }) {
  const { t } = useTranslation();
  const errorText = useErrorText();
  const refresh = useVault((s) => s.refresh);
  const [pw, setPw] = useState("");
  const [pw2, setPw2] = useState("");
  const [message, setMessage] = useState<{ ok: boolean; text: string } | null>(null);
  const [busy, setBusy] = useState(false);

  const run = async () => {
    if (kind === "export" && pw !== pw2) {
      setMessage({ ok: false, text: t("vault.password_mismatch") });
      return;
    }
    setBusy(true);
    try {
      if (kind === "export") {
        const path = await bridge.pickSavePath("bibliotheque-signatures.lbpvault", "lbpvault");
        if (!path) return;
        await bridge.vaultExport(path, pw);
        setMessage({ ok: true, text: t("vault.export_done") });
      } else {
        const [path] = await bridge.pickFiles(["lbpvault"], false);
        if (!path) return;
        const n = await bridge.vaultImport(path, pw);
        await refresh();
        setMessage({ ok: true, text: t("vault.import_done", { count: n }) });
      }
      setPw("");
      setPw2("");
    } catch (e) {
      setMessage({ ok: false, text: errorText(e) });
    } finally {
      setBusy(false);
    }
  };

  return (
    <Modal open={kind !== null} title={kind === "import" ? t("vault.import") : t("vault.export")} onClose={onClose}>
      <p className="text-sm text-muted">{kind === "import" ? t("vault.import_body") : t("vault.export_body")}</p>
      <input type="password" autoComplete="off" placeholder={t("vault.file_password")} aria-label={t("vault.file_password")} value={pw} onChange={(e) => { setPw(e.target.value); }} className={inputClass} />
      {kind === "export" && (
        <input type="password" autoComplete="off" placeholder={t("vault.confirm_password")} aria-label={t("vault.confirm_password")} value={pw2} onChange={(e) => { setPw2(e.target.value); }} className={inputClass} />
      )}
      {message && <p role="status" className={`text-xs ${message.ok ? "text-success" : "text-danger"}`}>{message.text}</p>}
      <div className="flex justify-end gap-2">
        <button type="button" onClick={onClose} className={secondaryClass}>{t("viewer.close")}</button>
        <button type="button" disabled={busy || pw.length < 6} onClick={() => void run()} className={primaryClass}>
          {kind === "import" ? t("vault.import_choose") : t("vault.export_choose")}
        </button>
      </div>
    </Modal>
  );
}

export function Library() {
  const { t } = useTranslation();
  const { status, items: all, refresh, lock, reorder } = useVault();
  const items = all.filter((m) => m.kind !== "certificate");
  const [creating, setCreating] = useState(false);
  const [security, setSecurity] = useState(false);
  const [transfer, setTransfer] = useState<"export" | "import" | null>(null);

  useEffect(() => {
    void refresh();
  }, [refresh]);

  const move = (from: number, to: number) => {
    if (to < 0 || to >= items.length || from === to) return;
    const ids = items.map((m) => m.id);
    const [moved] = ids.splice(from, 1);
    if (moved) ids.splice(to, 0, moved);
    void reorder(ids);
  };

  const locked = status?.locked ?? true;
  return (
    <main className="flex min-w-0 flex-1 flex-col gap-5 overflow-y-auto px-9 py-7">
      <div className="flex flex-wrap items-center gap-3">
        <h1 className="text-2xl font-bold tracking-tight">{t("vault.title")}</h1>
        {status && (
          <span className={`flex items-center gap-1.5 rounded-full px-2.5 py-1 text-xs font-semibold ${locked ? "bg-sunken text-muted" : "bg-success-soft text-success"}`}>
            <Icon d={ICONS.lock} size={12} />
            {locked ? t("vault.badge_locked") : status.mode === "none" ? t("vault.badge_encrypted") : t("vault.badge_unlocked")}
          </span>
        )}
        <div className="ml-auto flex flex-wrap gap-2">
          {!locked && status?.mode !== "none" && (
            <button type="button" onClick={() => void lock()} className={secondaryClass}>{t("vault.lock")}</button>
          )}
          <button type="button" disabled={locked} onClick={() => { setSecurity(true); }} className={secondaryClass}>{t("vault.security")}</button>
          <button type="button" disabled={locked} onClick={() => { setTransfer("import"); }} className={secondaryClass}>{t("vault.import")}</button>
          <button type="button" disabled={locked || items.length === 0} onClick={() => { setTransfer("export"); }} className={secondaryClass}>{t("vault.export")}</button>
          <button type="button" disabled={locked} onClick={() => { setCreating(true); }} className={primaryClass}>{t("vault.new")}</button>
        </div>
      </div>
      <p className="max-w-3xl text-sm text-muted">{t("vault.intro")}</p>

      {locked ? (
        <LockPanel />
      ) : items.length === 0 ? (
        <div className="flex flex-col items-center gap-3 rounded-2xl border-2 border-dashed border-line-strong py-16 text-center">
          <svg width="64" height="40" viewBox="0 0 220 76" aria-hidden="true"><path d="M10 52c14-30 26-38 30-26s-10 30 2 24 22-40 30-30-6 26 6 22 14-18 22-16 2 12 14 8 18-12 30-10 22 4 50 2" fill="none" stroke="var(--accent)" strokeWidth="6" strokeLinecap="round" /></svg>
          <p className="font-semibold">{t("vault.empty_title")}</p>
          <p className="max-w-sm text-sm text-muted">{t("vault.empty_body")}</p>
          <button type="button" onClick={() => { setCreating(true); }} className={primaryClass}>{t("vault.new")}</button>
        </div>
      ) : (
        <ul className="grid grid-cols-[repeat(auto-fill,minmax(230px,1fr))] gap-3.5">
          {items.map((item, i) => (
            <Card key={item.id} item={item} index={i} count={items.length} onMove={move} />
          ))}
        </ul>
      )}

      {!locked && <div className="mt-4 border-t border-line pt-6"><Certificates /></div>}

      <SignatureCreator open={creating} onClose={() => { setCreating(false); }} />
      {/* La clé remonte les fenêtres à chaque ouverture : état remis à zéro. */}
      <SecurityDialog key={`security-${String(security)}`} open={security} onClose={() => { setSecurity(false); }} />
      <TransferDialog key={`transfer-${transfer ?? "none"}`} kind={transfer} onClose={() => { setTransfer(null); }} />
    </main>
  );
}
