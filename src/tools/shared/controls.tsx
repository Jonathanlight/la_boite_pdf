/** Contrôles communs aux panneaux de réglages des outils. */
import type { ReactNode } from "react";
import { useTranslation } from "react-i18next";

export type PageSelection =
  | { kind: "all" | "even" | "odd" | "portrait" | "landscape" }
  | { kind: "ranges"; value: string };

export function Segmented<T extends string>({
  label,
  value,
  options,
  render,
  onChange,
  columns = 3,
}: {
  label: string;
  value: T;
  options: readonly T[];
  render: (v: T) => string;
  onChange: (v: T) => void;
  columns?: number;
}) {
  return (
    <fieldset className="flex flex-col gap-2">
      <legend className="mb-2 text-[13px] font-semibold">{label}</legend>
      <div className="grid gap-1.5" style={{ gridTemplateColumns: `repeat(${columns}, minmax(0, 1fr))` }}>
        {options.map((o) => (
          <label
            key={o}
            className={`flex h-9 cursor-pointer items-center justify-center rounded-lg border px-1 text-center text-[13px] transition-colors has-[:focus-visible]:outline-2 has-[:focus-visible]:outline-accent ${
              value === o ? "border-accent bg-accent-soft font-semibold text-accent-text" : "border-line-strong hover:bg-sunken"
            }`}
          >
            <input type="radio" name={label} value={o} checked={value === o} onChange={() => { onChange(o); }} className="sr-only" />
            {render(o)}
          </label>
        ))}
      </div>
    </fieldset>
  );
}

export function Field({ label, hint, children }: { label: string; hint?: string; children: ReactNode }) {
  return (
    <label className="flex flex-col gap-1 text-[13px]">
      <span className="font-semibold">{label}</span>
      {children}
      {hint && <span className="text-xs text-subtle">{hint}</span>}
    </label>
  );
}

export const inputSm = "h-9 rounded-lg border border-line-strong bg-surface px-2.5 text-[13px] outline-none focus:border-accent";

export function NumberInput({ value, onChange, min, max, step = 1, suffix }: {
  value: number;
  onChange: (n: number) => void;
  min?: number;
  max?: number;
  step?: number;
  suffix?: string;
}) {
  return (
    <span className="flex items-center gap-1.5">
      <input
        type="number"
        value={Number.isFinite(value) ? value : ""}
        min={min}
        max={max}
        step={step}
        onChange={(e) => {
          const n = Number(e.target.value);
          if (Number.isFinite(n)) onChange(n);
        }}
        className={`${inputSm} w-24`}
      />
      {suffix && <span className="text-xs text-subtle">{suffix}</span>}
    </span>
  );
}

const SELECTIONS = ["all", "even", "odd", "portrait", "landscape", "ranges"] as const;

export function PageSelectionField({ value, onChange, label }: { value: PageSelection; onChange: (v: PageSelection) => void; label?: string }) {
  const { t } = useTranslation();
  return (
    <div className="flex flex-col gap-2">
      <Segmented
        label={label ?? t("rotate.pages")}
        value={value.kind}
        options={SELECTIONS}
        render={(k) => t(`rotate.sel_${k}`)}
        onChange={(kind) => {
          onChange(kind === "ranges" ? { kind, value: "" } : { kind });
        }}
      />
      {value.kind === "ranges" && (
        <input
          value={value.value}
          aria-label={t("rotate.sel_ranges")}
          placeholder={t("rotate.ranges_hint")}
          onChange={(e) => {
            onChange({ kind: "ranges", value: e.target.value });
          }}
          className={inputSm}
        />
      )}
    </div>
  );
}
