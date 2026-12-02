/**
 * Réglages des outils d'intelligence locale : modèle Ollama installé sur
 * cet ordinateur (détecté à l'ouverture), puis longueur du résumé ou
 * langue cible de la traduction.
 */
import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";

import { bridge, isErrorPayload } from "@/lib/bridge";

import { Field, Segmented, inputSm } from "../shared/controls";

export interface SummarizeValue {
  model: string;
  length: "short" | "detailed" | "key_points";
  language: string;
}

export interface TranslateValue {
  model: string;
  target: string;
}

export const SUMMARIZE_DEFAULTS: SummarizeValue = { model: "", length: "short", language: "" };
export const TRANSLATE_DEFAULTS: TranslateValue = { model: "", target: "English" };

const TARGETS = ["English", "français", "español", "Deutsch", "italiano", "português", "Nederlands", "polski", "русский", "中文", "日本語", "العربية"];

function ModelPicker({ value, onChange }: { value: string; onChange: (m: string) => void }) {
  const { t } = useTranslation();
  const [models, setModels] = useState<string[] | null>(null);
  const [error, setError] = useState<{ code: string; message: string } | null>(null);
  useEffect(() => {
    let alive = true;
    bridge.llmModels().then(
      (list) => {
        if (!alive) return;
        const names = list.map((m) => m.name);
        setModels(names);
        if (!value && names[0]) onChange(names[0]);
      },
      (e: unknown) => {
        if (alive) setError(isErrorPayload(e) ? e : { code: "internal", message: String(e) });
      },
    );
    return () => {
      alive = false;
    };
    // Détection une fois, à l'ouverture de l'outil.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);
  if (error) {
    return (
      <div className="rounded-[10px] bg-warning-soft p-3 text-xs leading-relaxed text-warning">
        {error.code === "missing_component" ? t("ai.absent") : error.code === "invalid_options" ? t("ai.disabled") : error.message}
      </div>
    );
  }
  if (!models) return <p className="text-xs text-muted">{t("ai.detecting")}</p>;
  if (models.length === 0) return <p className="rounded-[10px] bg-warning-soft p-3 text-xs text-warning">{t("ai.no_model")}</p>;
  return (
    <Field label={t("ai.model")}>
      <select value={value} onChange={(e) => { onChange(e.target.value); }} className={inputSm}>
        {models.map((m) => <option key={m} value={m}>{m}</option>)}
      </select>
    </Field>
  );
}

export function SummarizeOptions({ value, onChange }: { value: SummarizeValue; onChange: (v: SummarizeValue) => void }) {
  const { t } = useTranslation();
  return (
    <div className="flex flex-col gap-5">
      <ModelPicker value={value.model} onChange={(model) => { onChange({ ...value, model }); }} />
      <Segmented label={t("ai.length")} value={value.length} options={["short", "detailed", "key_points"] as const} render={(l) => t(`ai.length_${l}`)} onChange={(length) => { onChange({ ...value, length }); }} />
      <Field label={t("ai.summary_language")}>
        <select value={value.language} onChange={(e) => { onChange({ ...value, language: e.target.value }); }} className={inputSm}>
          <option value="">{t("ai.same_language")}</option>
          {TARGETS.map((l) => <option key={l} value={l}>{l}</option>)}
        </select>
      </Field>
      <p className="rounded-[10px] bg-sunken p-3 text-xs leading-relaxed text-muted">{t("ai.summary_note")}</p>
    </div>
  );
}

export function TranslateOptions({ value, onChange }: { value: TranslateValue; onChange: (v: TranslateValue) => void }) {
  const { t } = useTranslation();
  return (
    <div className="flex flex-col gap-5">
      <ModelPicker value={value.model} onChange={(model) => { onChange({ ...value, model }); }} />
      <Field label={t("ai.target")}>
        <select value={value.target} onChange={(e) => { onChange({ ...value, target: e.target.value }); }} className={inputSm}>
          {TARGETS.map((l) => <option key={l} value={l}>{l}</option>)}
        </select>
      </Field>
      <p className="rounded-[10px] bg-warning-soft p-3 text-xs leading-relaxed text-warning">{t("ai.translate_note")}</p>
    </div>
  );
}
