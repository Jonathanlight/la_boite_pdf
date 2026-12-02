/**
 * Services d'IA en ligne : activation un par un, clé d'API (gardée dans le
 * trousseau du système, jamais réaffichée), modèle, adresse pour un
 * service compatible OpenAI. Aucune connexion ici, sauf « Charger les
 * modèles » sur clic.
 */
import { useCallback, useEffect, useState } from "react";
import { useTranslation } from "react-i18next";

import { bridge, isErrorPayload, type AiProvider } from "@/lib/bridge";

import { Modal } from "./Modal";

function ProviderRow({ p, onChanged }: { p: AiProvider; onChanged: () => void }) {
  const { t } = useTranslation();
  const [key, setKey] = useState("");
  const [model, setModel] = useState(p.model);
  const [base, setBase] = useState(p.base_url ?? "");
  const [models, setModels] = useState<string[] | null>(null);
  const [error, setError] = useState<string | null>(null);
  const err = (e: unknown) => { setError(isErrorPayload(e) ? e.message : String(e)); };

  const configure = async (patch: Partial<{ enabled: boolean; model: string; base_url: string | null }>) => {
    setError(null);
    try {
      await bridge.aiConfigure(p.id, { enabled: p.enabled, model, base_url: p.id === "custom" ? base || null : null, ...patch });
      onChanged();
    } catch (e) {
      err(e);
    }
  };

  return (
    <li className="flex flex-col gap-2 border-b border-line py-3 last:border-b-0">
      <label className="flex items-center gap-2">
        <input type="checkbox" checked={p.enabled} onChange={(e) => void configure({ enabled: e.target.checked })} className="size-4" />
        <span className="font-semibold">{p.name}</span>
        <span className="ml-auto text-xs text-subtle">{p.host || "—"}</span>
      </label>
      {p.enabled && (
        <div className="flex flex-col gap-2 pl-6">
          {p.id === "custom" && (
            <input value={base} placeholder="https://…/v1" onChange={(e) => { setBase(e.target.value); }} onBlur={() => void configure({ base_url: base || null })} className="h-8 rounded-lg border border-line-strong bg-surface px-2 text-xs" aria-label={t("cloud.base_url")} />
          )}
          <div className="flex items-center gap-2">
            {p.has_key ? (
              <>
                <span className="text-xs text-success">{t("cloud.key_saved")}</span>
                <button type="button" onClick={() => void bridge.aiForgetKey(p.id).then(onChanged, err)} className="text-xs text-danger hover:underline">{t("cloud.forget_key")}</button>
              </>
            ) : (
              <>
                <input type="password" autoComplete="off" value={key} placeholder={t("cloud.key_placeholder")} onChange={(e) => { setKey(e.target.value); }} className="h-8 flex-1 rounded-lg border border-line-strong bg-surface px-2 text-xs" aria-label={t("cloud.key")} />
                <button type="button" disabled={key.trim() === ""} onClick={() => void bridge.aiSetKey(p.id, key).then(() => { setKey(""); onChanged(); }, err)} className="h-8 rounded-lg border border-line-strong px-2 text-xs hover:bg-sunken disabled:opacity-40">{t("cloud.save_key")}</button>
              </>
            )}
          </div>
          <div className="flex items-center gap-2">
            {models ? (
              <select value={model} onChange={(e) => { setModel(e.target.value); void configure({ model: e.target.value }); }} className="h-8 flex-1 rounded-lg border border-line-strong bg-surface px-2 text-xs" aria-label={t("ai.model")}>
                {!models.includes(model) && model && <option value={model}>{model}</option>}
                {models.map((m) => <option key={m} value={m}>{m}</option>)}
              </select>
            ) : (
              <input value={model} placeholder={t("cloud.model_placeholder")} onChange={(e) => { setModel(e.target.value.trim()); }} onBlur={() => void configure({ model })} className="h-8 flex-1 rounded-lg border border-line-strong bg-surface px-2 text-xs" aria-label={t("ai.model")} />
            )}
            <button type="button" disabled={!p.has_key} onClick={() => void bridge.aiModels(p.id).then(setModels, err)} title={t("cloud.load_models_hint")} className="h-8 rounded-lg border border-line-strong px-2 text-xs hover:bg-sunken disabled:opacity-40">{t("cloud.load_models")}</button>
          </div>
          {error && <p role="alert" className="text-xs text-danger">{error}</p>}
        </div>
      )}
    </li>
  );
}

export function AiProvidersDialog({ open, onClose }: { open: boolean; onClose: () => void }) {
  const { t } = useTranslation();
  const [providers, setProviders] = useState<AiProvider[]>([]);
  const reload = useCallback(() => {
    void bridge.aiProviders().then(setProviders, () => undefined);
  }, []);
  useEffect(() => {
    if (open) reload();
  }, [open, reload]);
  return (
    <Modal open={open} onClose={onClose} title={t("cloud.title")} width={560}>
      <div className="flex flex-col gap-3 text-[13px]">
        <p className="rounded-lg bg-warning-soft p-3 text-xs leading-relaxed text-warning">{t("cloud.warning")}</p>
        <ul className="max-h-[60vh] overflow-y-auto">
          {providers.map((p) => <ProviderRow key={p.id} p={p} onChanged={reload} />)}
        </ul>
      </div>
    </Modal>
  );
}
