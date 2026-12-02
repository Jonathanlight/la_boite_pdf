/** Préférences : dossier de sortie par défaut et langue. */
import { useState } from "react";
import { useTranslation } from "react-i18next";

import { bridge, isErrorPayload, type Prefs } from "@/lib/bridge";
import { baseName, useUi } from "@/stores/ui";

import { AiProvidersDialog } from "./AiProvidersDialog";
import { Modal } from "./Modal";

export function PrefsDialog({ open, onClose }: { open: boolean; onClose: () => void }) {
  const { t, i18n } = useTranslation();
  const prefs = useUi((s) => s.prefs);
  const setPrefs = useUi((s) => s.setPrefs);
  const [error, setError] = useState<string | null>(null);
  const [cloudOpen, setCloudOpen] = useState(false);
  const [update, setUpdate] = useState<null | "checking" | "none" | "installing" | { version: string }>(null);

  const check = async () => {
    setError(null);
    setUpdate("checking");
    try {
      const found = await bridge.updateCheck();
      setUpdate(found ? { version: found.version } : "none");
    } catch (e) {
      setUpdate(null);
      setError(isErrorPayload(e) ? (e.code === "update_unavailable" ? t("prefs.update_unavailable") : e.message) : String(e));
    }
  };

  const install = async () => {
    setUpdate("installing");
    try {
      await bridge.updateInstall();
    } catch (e) {
      setUpdate(null);
      setError(isErrorPayload(e) ? e.message : String(e));
    }
  };

  const save = async (next: Prefs) => {
    try {
      const saved = await bridge.prefsSet(next);
      setPrefs(saved);
      void i18n.changeLanguage(saved.language ?? (navigator.language.toLowerCase().startsWith("fr") ? "fr" : "en"));
    } catch (e) {
      setError(isErrorPayload(e) ? e.message : String(e));
    }
  };

  const chooseFolder = async () => {
    const dir = await bridge.pickFolder();
    if (dir) await save({ ...prefs, output_dir: dir });
  };

  return (
    <Modal open={open} onClose={() => { setError(null); onClose(); }} title={t("prefs.title")}>
      <div className="flex flex-col gap-5 text-[13px]">
        <section className="flex flex-col gap-2">
          <h3 className="font-semibold">{t("prefs.output")}</h3>
          <p className="text-muted">{prefs.output_dir ? t("prefs.output_folder", { name: baseName(prefs.output_dir) }) : t("prefs.output_same")}</p>
          <div className="flex gap-2">
            <button type="button" onClick={() => void chooseFolder()} className="h-9 rounded-lg border border-line-strong px-3 hover:bg-sunken">{t("prefs.choose")}</button>
            {prefs.output_dir && <button type="button" onClick={() => void save({ ...prefs, output_dir: null })} className="h-9 rounded-lg px-3 text-muted hover:bg-sunken">{t("prefs.reset_output")}</button>}
          </div>
        </section>
        <section className="flex flex-col gap-2">
          <h3 className="font-semibold">{t("prefs.language")}</h3>
          <select value={prefs.language ?? ""} onChange={(e) => void save({ ...prefs, language: e.target.value === "" ? null : (e.target.value as "fr" | "en") })} className="h-9 w-56 rounded-lg border border-line-strong bg-surface px-2">
            <option value="">{t("prefs.language_system")}</option>
            <option value="fr">Français</option>
            <option value="en">English</option>
          </select>
        </section>
        <section className="flex flex-col gap-2">
          <h3 className="font-semibold">{t("prefs.intelligence")}</h3>
          <label className="flex items-start gap-2">
            <input type="checkbox" checked={prefs.intelligence} onChange={(e) => void save({ ...prefs, intelligence: e.target.checked })} className="mt-0.5 size-4" />
            <span>{t("prefs.intelligence_enable")}<span className="block text-xs text-muted">{t("prefs.intelligence_hint")}</span></span>
          </label>
          <button type="button" onClick={() => { setCloudOpen(true); }} className="self-start text-accent-text hover:underline">{t("cloud.open")}</button>
          <AiProvidersDialog open={cloudOpen} onClose={() => { setCloudOpen(false); }} />
        </section>
        <section className="flex flex-col gap-2">
          <h3 className="font-semibold">{t("prefs.updates")}</h3>
          <label className="flex items-start gap-2">
            <input type="checkbox" checked={prefs.auto_update} onChange={(e) => void save({ ...prefs, auto_update: e.target.checked })} className="mt-0.5 size-4" />
            <span>{t("prefs.auto_update")}<span className="block text-xs text-muted">{t("prefs.updates_note")}</span></span>
          </label>
          <div className="flex items-center gap-2">
            <button type="button" disabled={update === "checking" || update === "installing"} onClick={() => void check()} className="h-9 rounded-lg border border-line-strong px-3 hover:bg-sunken disabled:opacity-40">{t("prefs.check_now")}</button>
            {typeof update === "object" && update && (
              <button type="button" onClick={() => void install()} className="h-9 rounded-lg bg-accent px-3 font-semibold text-on-accent">{t("prefs.install", { version: update.version })}</button>
            )}
          </div>
          {update === "none" && <p className="text-xs text-success">{t("prefs.up_to_date")}</p>}
          {update === "installing" && <p className="text-xs text-muted">{t("prefs.installing")}</p>}
        </section>
        {error && <p role="alert" className="text-danger">{error}</p>}
      </div>
    </Modal>
  );
}
