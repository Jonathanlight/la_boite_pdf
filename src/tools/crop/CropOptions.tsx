import { useRef, useState } from "react";
import { useTranslation } from "react-i18next";

import { PageThumb } from "@/components/PageThumb";
import { bridge, isErrorPayload } from "@/lib/bridge";
import { usePasswords } from "@/stores/passwords";

import type { OptionsProps } from "../registry";
import { Field, NumberInput, PageSelectionField, Segmented, type PageSelection } from "../shared/controls";

type Area =
  | { mode: "margins"; top: number; right: number; bottom: number; left: number }
  | { mode: "box"; x: number; y: number; width: number; height: number };

export interface CropOptionsValue {
  area: Area;
  pages: PageSelection;
}

export const CROP_DEFAULTS: CropOptionsValue = {
  area: { mode: "margins", top: 0, right: 0, bottom: 0, left: 0 },
  pages: { kind: "all" },
};

const MM = 72 / 25.4;
const toMm = (pt: number) => Math.round((pt / MM) * 10) / 10;

export function CropOptions({ value, onChange, files }: OptionsProps<CropOptionsValue>) {
  const { t } = useTranslation();
  const preview = files[0];
  const frame = useRef<HTMLDivElement>(null);
  const start = useRef<{ x: number; y: number } | null>(null);
  const [detecting, setDetecting] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const rel = (e: React.PointerEvent) => {
    const r = frame.current?.getBoundingClientRect();
    if (!r) return { x: 0, y: 0 };
    return { x: Math.min(1, Math.max(0, (e.clientX - r.left) / r.width)), y: Math.min(1, Math.max(0, (e.clientY - r.top) / r.height)) };
  };

  const detect = async () => {
    if (!preview) return;
    setDetecting(true);
    setError(null);
    try {
      const password = usePasswords.getState().get(preview);
      const box = await bridge.detectContentBox(password !== undefined ? { path: preview, password } : { path: preview }, 1);
      if (box) onChange({ ...value, area: { mode: "box", x: box[0], y: box[1], width: box[2], height: box[3] } });
      else setError(t("crop.empty_page"));
    } catch (e) {
      setError(isErrorPayload(e) ? t(`errors.${e.code}`, { defaultValue: e.message }) : String(e));
    } finally {
      setDetecting(false);
    }
  };

  const area = value.area;
  const setMargin = (k: "top" | "right" | "bottom" | "left", mm: number) => {
    if (area.mode === "margins") onChange({ ...value, area: { ...area, [k]: Math.max(0, mm) * MM } });
  };

  return (
    <div className="flex flex-col gap-4 text-[13px]">
      <Segmented
        label={t("crop.mode")}
        value={area.mode}
        options={["margins", "box"] as const}
        columns={2}
        render={(m) => t(`crop.mode_${m}`)}
        onChange={(m) => {
          onChange({ ...value, area: m === "margins" ? { mode: "margins", top: 0, right: 0, bottom: 0, left: 0 } : { mode: "box", x: 0.05, y: 0.05, width: 0.9, height: 0.9 } });
        }}
      />
      {area.mode === "margins" ? (
        <div className="grid grid-cols-2 gap-3">
          {(["top", "bottom", "left", "right"] as const).map((k) => (
            <Field key={k} label={t(`crop.${k}`)}>
              <NumberInput value={toMm(area[k])} min={0} step={1} onChange={(mm) => { setMargin(k, mm); }} suffix="mm" />
            </Field>
          ))}
        </div>
      ) : (
        preview && (
          <div className="flex flex-col gap-1.5">
            <span className="text-xs text-muted">{t("crop.draw_hint")}</span>
            <div
              ref={frame}
              className="relative w-fit cursor-crosshair touch-none select-none"
              onPointerDown={(e) => {
                e.currentTarget.setPointerCapture(e.pointerId);
                start.current = rel(e);
              }}
              onPointerUp={(e) => {
                const s = start.current;
                start.current = null;
                if (!s) return;
                const p = rel(e);
                const box = { x: Math.min(s.x, p.x), y: Math.min(s.y, p.y), width: Math.abs(p.x - s.x), height: Math.abs(p.y - s.y) };
                if (box.width > 0.05 && box.height > 0.05) onChange({ ...value, area: { mode: "box", ...box } });
              }}
            >
              <PageThumb path={preview} page={1} width={240} />
              <div className="pointer-events-none absolute inset-0 bg-black/35" style={{ clipPath: `polygon(0 0, 100% 0, 100% 100%, 0 100%, 0 0, ${area.x * 100}% ${area.y * 100}%, ${area.x * 100}% ${(area.y + area.height) * 100}%, ${(area.x + area.width) * 100}% ${(area.y + area.height) * 100}%, ${(area.x + area.width) * 100}% ${area.y * 100}%, ${area.x * 100}% ${area.y * 100}%)` }} />
              <div className="pointer-events-none absolute border-2 border-accent" style={{ left: `${area.x * 100}%`, top: `${area.y * 100}%`, width: `${area.width * 100}%`, height: `${area.height * 100}%` }} />
            </div>
          </div>
        )
      )}
      <button type="button" disabled={!preview || detecting} onClick={() => void detect()} className="h-9 rounded-lg border border-line-strong text-[13px] font-medium hover:bg-sunken disabled:opacity-40">
        {detecting ? "…" : t("crop.auto")}
      </button>
      {error && <p role="alert" className="text-xs text-danger">{error}</p>}
      <PageSelectionField value={value.pages} onChange={(pages) => { onChange({ ...value, pages }); }} />
      <p className="rounded-lg bg-sunken p-2.5 text-xs text-muted">{t("crop.note")}</p>
    </div>
  );
}
