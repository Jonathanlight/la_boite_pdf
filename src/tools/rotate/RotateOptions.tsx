import { useTranslation } from "react-i18next";

export interface RotateOptionsValue {
  angle: "90" | "180" | "270";
  pages:
    | { kind: "all" | "even" | "odd" | "portrait" | "landscape" }
    | { kind: "ranges"; value: string };
}

export const ROTATE_DEFAULTS: RotateOptionsValue = { angle: "90", pages: { kind: "all" } };

const ANGLES = ["90", "180", "270"] as const;
const SELECTIONS = ["all", "even", "odd", "portrait", "landscape", "ranges"] as const;

function Segmented<T extends string>({
  label,
  value,
  options,
  render,
  onChange,
}: {
  label: string;
  value: T;
  options: readonly T[];
  render: (v: T) => string;
  onChange: (v: T) => void;
}) {
  return (
    <fieldset className="flex flex-col gap-2">
      <legend className="mb-2 text-[13px] font-semibold">{label}</legend>
      <div className="grid grid-cols-3 gap-1.5">
        {options.map((o) => (
          <label
            key={o}
            className={`flex h-9 cursor-pointer items-center justify-center rounded-lg border text-[13px] transition-colors has-[:focus-visible]:outline-2 has-[:focus-visible]:outline-accent ${
              value === o ? "border-accent bg-accent-soft font-semibold text-accent-text" : "border-line-strong hover:bg-sunken"
            }`}
          >
            <input
              type="radio"
              name={label}
              value={o}
              checked={value === o}
              onChange={() => {
                onChange(o);
              }}
              className="sr-only"
            />
            {render(o)}
          </label>
        ))}
      </div>
    </fieldset>
  );
}

export function RotateOptions({
  value,
  onChange,
}: {
  value: RotateOptionsValue;
  onChange: (v: RotateOptionsValue) => void;
}) {
  const { t } = useTranslation();
  return (
    <div className="flex flex-col gap-5">
      <Segmented
        label={t("rotate.angle")}
        value={value.angle}
        options={ANGLES}
        render={(a) => `${a}°`}
        onChange={(angle) => {
          onChange({ ...value, angle });
        }}
      />
      <Segmented
        label={t("rotate.pages")}
        value={value.pages.kind}
        options={SELECTIONS}
        render={(k) => t(`rotate.sel_${k}`)}
        onChange={(kind) => {
          onChange({ ...value, pages: kind === "ranges" ? { kind, value: "" } : { kind } });
        }}
      />
      {value.pages.kind === "ranges" && (
        <label className="-mt-2 flex flex-col gap-1.5 text-[13px]">
          <span className="sr-only">{t("rotate.sel_ranges")}</span>
          <input
            value={value.pages.value}
            placeholder={t("rotate.ranges_hint")}
            onChange={(e) => {
              onChange({ ...value, pages: { kind: "ranges", value: e.target.value } });
            }}
            className="h-9 rounded-lg border border-line-strong bg-surface px-3 outline-none focus:border-accent"
          />
        </label>
      )}
    </div>
  );
}
