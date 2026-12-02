import { useRef, useState } from "react";
import { useTranslation } from "react-i18next";

import { strokePath, strokesToSvg, type PenSettings, type Point, type Stroke } from "@/lib/signature/freehand";

import { Icon, ICONS } from "../Icon";

const WIDTH = 640;
const HEIGHT = 220;

/** Zone de dessin : souris, trackpad ou stylet (pression si disponible). */
export function DrawPad({ color, onChange }: { color: string; onChange: (svg: string | null) => void }) {
  const { t } = useTranslation();
  const [strokes, setStrokes] = useState<Stroke[]>([]);
  const [current, setCurrent] = useState<Stroke | null>(null);
  const [settings, setSettings] = useState<PenSettings>({ size: 6, smoothing: 0.5 });
  const svg = useRef<SVGSVGElement>(null);

  const emit = (next: Stroke[], s = settings) => {
    onChange(strokesToSvg(next, s));
  };

  type PointerLike = Pick<PointerEvent, "clientX" | "clientY" | "pointerType" | "pressure">;
  const point = (e: PointerLike): Point => {
    const rect = svg.current?.getBoundingClientRect();
    const sx = rect ? WIDTH / rect.width : 1;
    const sy = rect ? HEIGHT / rect.height : 1;
    return {
      x: (e.clientX - (rect?.left ?? 0)) * sx,
      y: (e.clientY - (rect?.top ?? 0)) * sy,
      pressure: e.pointerType === "pen" ? e.pressure : 0.5,
    };
  };

  const down = (e: React.PointerEvent) => {
    e.currentTarget.setPointerCapture(e.pointerId);
    setCurrent({ points: [point(e)], pen: e.pointerType === "pen" });
  };
  const move = (e: React.PointerEvent) => {
    if (!current) return;
    // Points intermédiaires du stylet, si la webview les fournit.
    const native = e.nativeEvent;
    const events = "getCoalescedEvents" in native && native.getCoalescedEvents().length > 0 ? native.getCoalescedEvents() : [native];
    const pts = events.map(point);
    setCurrent({ ...current, points: [...current.points, ...pts] });
  };
  const up = () => {
    if (!current) return;
    const next = [...strokes, current];
    setStrokes(next);
    setCurrent(null);
    emit(next);
  };

  const undo = () => {
    const next = strokes.slice(0, -1);
    setStrokes(next);
    emit(next);
  };
  const clear = () => {
    setStrokes([]);
    emit([]);
  };

  return (
    <div className="flex flex-col gap-3">
      <div className="relative overflow-hidden rounded-xl border border-line-strong bg-white">
        <svg
          ref={svg}
          viewBox={`0 0 ${WIDTH} ${HEIGHT}`}
          className="block h-[220px] w-full cursor-crosshair touch-none"
          role="img"
          aria-label={t("sig.draw_area")}
          onPointerDown={down}
          onPointerMove={move}
          onPointerUp={up}
          onPointerCancel={up}
        >
          <line x1="40" x2={WIDTH - 40} y1={HEIGHT - 50} y2={HEIGHT - 50} stroke="#D4D4CD" strokeDasharray="4 6" />
          {[...strokes, ...(current ? [current] : [])].map((s, i) => (
            <path key={i} d={strokePath(s, settings)} fill={color} />
          ))}
        </svg>
        {strokes.length === 0 && !current && (
          <p className="pointer-events-none absolute inset-x-0 top-1/2 -translate-y-1/2 text-center text-sm text-[#8A8C94]">
            {t("sig.draw_hint")}
          </p>
        )}
      </div>
      <div className="flex flex-wrap items-center gap-4 text-[13px]">
        <label className="flex items-center gap-2">
          {t("sig.thickness")}
          <input
            type="range"
            min={2}
            max={14}
            step={0.5}
            value={settings.size}
            onChange={(e) => {
              const s = { ...settings, size: Number(e.target.value) };
              setSettings(s);
              emit(strokes, s);
            }}
            className="w-28 accent-[var(--accent)]"
          />
        </label>
        <label className="flex items-center gap-2">
          {t("sig.smoothing")}
          <input
            type="range"
            min={0}
            max={0.95}
            step={0.05}
            value={settings.smoothing}
            onChange={(e) => {
              const s = { ...settings, smoothing: Number(e.target.value) };
              setSettings(s);
              emit(strokes, s);
            }}
            className="w-28 accent-[var(--accent)]"
          />
        </label>
        <div className="ml-auto flex gap-2">
          <button type="button" onClick={undo} disabled={strokes.length === 0} className="h-8 rounded-lg px-3 hover:bg-sunken disabled:opacity-40">
            {t("sig.undo_stroke")}
          </button>
          <button type="button" onClick={clear} disabled={strokes.length === 0} className="flex h-8 items-center gap-1 rounded-lg px-3 hover:bg-sunken disabled:opacity-40">
            <Icon d={ICONS.close} size={14} />
            {t("sig.clear")}
          </button>
        </div>
      </div>
    </div>
  );
}
