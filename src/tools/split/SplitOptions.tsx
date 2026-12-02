import { useTranslation } from "react-i18next";

import type { OptionsProps } from "../registry";
import { Field, inputSm, NumberInput, Segmented } from "../shared/controls";

export type SplitOptionsValue =
  | { mode: "ranges"; ranges: string; merge: boolean }
  | { mode: "every"; n: number }
  | { mode: "extract"; pages: string }
  | { mode: "single" }
  | { mode: "max_size"; max_bytes: number };

export const SPLIT_DEFAULTS: SplitOptionsValue = { mode: "ranges", ranges: "", merge: false };

const MODES = ["ranges", "every", "extract", "single", "max_size"] as const;

export function SplitOptions({ value, onChange }: OptionsProps<SplitOptionsValue>) {
  const { t } = useTranslation();
  const setMode = (mode: (typeof MODES)[number]) => {
    switch (mode) {
      case "ranges":
        onChange({ mode, ranges: "", merge: false });
        break;
      case "every":
        onChange({ mode, n: 2 });
        break;
      case "extract":
        onChange({ mode, pages: "" });
        break;
      case "single":
        onChange({ mode });
        break;
      case "max_size":
        onChange({ mode, max_bytes: 5 * 1024 * 1024 });
        break;
    }
  };
  return (
    <div className="flex flex-col gap-4 text-[13px]">
      <Segmented label={t("split.mode")} value={value.mode} options={MODES} columns={2} render={(m) => t(`split.mode_${m}`)} onChange={setMode} />
      {value.mode === "ranges" && (
        <>
          <Field label={t("split.ranges")} hint={t("split.ranges_hint")}>
            <input value={value.ranges} placeholder="1-3, 4-8, 9-" onChange={(e) => { onChange({ ...value, ranges: e.target.value }); }} className={inputSm} />
          </Field>
          <label className="flex items-center gap-2">
            <input type="checkbox" checked={value.merge} onChange={(e) => { onChange({ ...value, merge: e.target.checked }); }} className="size-4" />
            {t("split.merge_ranges")}
          </label>
        </>
      )}
      {value.mode === "every" && (
        <Field label={t("split.every")}>
          <NumberInput value={value.n} min={1} onChange={(n) => { onChange({ ...value, n: Math.max(1, Math.round(n)) }); }} suffix={t("split.pages_unit")} />
        </Field>
      )}
      {value.mode === "extract" && (
        <Field label={t("split.extract")} hint={t("split.extract_hint")}>
          <input value={value.pages} placeholder="1, 3, 5-7" onChange={(e) => { onChange({ ...value, pages: e.target.value }); }} className={inputSm} />
        </Field>
      )}
      {value.mode === "single" && <p className="text-muted">{t("split.single_hint")}</p>}
      {value.mode === "max_size" && (
        <Field label={t("split.max_size")} hint={t("split.max_size_hint")}>
          <NumberInput
            value={Math.round((value.max_bytes / 1024 / 1024) * 10) / 10}
            min={0.1}
            step={0.5}
            onChange={(mb) => { onChange({ ...value, max_bytes: Math.max(10_240, Math.round(mb * 1024 * 1024)) }); }}
            suffix="Mo"
          />
        </Field>
      )}
    </div>
  );
}
