/**
 * Import d'une image ou d'une photo de signature sur papier. Rust corrige
 * l'éclairage, applique le seuil et vectorise ; l'aperçu noir et blanc
 * permet de régler le seuil et de tracer le recadrage.
 */
import { useCallback, useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";

import { bridge, isErrorPayload } from "@/lib/bridge";
import { svgDataUrl } from "@/lib/signature/svg";

import { Icon, ICONS } from "../Icon";
import { MobileReceiver } from "../scan/MobileReceiver";

type Crop = [number, number, number, number];

const EXTENSIONS = ["png", "jpg", "jpeg", "webp", "tif", "tiff", "heic", "heif"];

export function ImportPad({ color, onChange }: { color: string; onChange: (svg: string | null) => void }) {
  const { t } = useTranslation();
  const [path, setPath] = useState<string | null>(null);
  const [threshold, setThreshold] = useState<number | null>(null);
  const [crop, setCrop] = useState<Crop | null>(null);
  const [preview, setPreview] = useState<string | null>(null);
  const [svg, setSvg] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const drag = useRef<{ x: number; y: number } | null>(null);
  const frame = useRef<HTMLDivElement>(null);

  useEffect(() => {
    if (!path) return;
    let alive = true;
    const timer = window.setTimeout(() => {
      setBusy(true);
      bridge
        .vectorize(path, { threshold, crop, preview: true })
        .then((r) => {
          if (!alive) return;
          setPreview(r.preview_png ?? null);
          setSvg(r.svg);
          setError(null);
          if (threshold === null) setThreshold(r.threshold);
          onChange(r.svg);
        })
        .catch((e: unknown) => {
          if (!alive) return;
          setSvg(null);
          onChange(null);
          setError(isErrorPayload(e) ? e.message : String(e));
        })
        .finally(() => {
          if (alive) setBusy(false);
        });
    }, 180);
    return () => {
      alive = false;
      window.clearTimeout(timer);
    };
  }, [path, threshold, crop, onChange]);

  const [mobile, setMobile] = useState(false);
  // Signature photographiée avec le téléphone : la dernière photo reçue.
  const fromMobile = useCallback((file: string) => {
    setMobile(false);
    setPath(file);
    setThreshold(null);
    setCrop(null);
  }, []);

  const pick = async () => {
    const [file] = await bridge.pickFiles(EXTENSIONS, false);
    if (file) {
      setPath(file);
      setThreshold(null);
      setCrop(null);
    }
  };

  const rel = (e: React.PointerEvent) => {
    const r = frame.current?.getBoundingClientRect();
    if (!r) return { x: 0, y: 0 };
    return {
      x: Math.min(1, Math.max(0, (e.clientX - r.left) / r.width)),
      y: Math.min(1, Math.max(0, (e.clientY - r.top) / r.height)),
    };
  };

  if (mobile) {
    return <MobileReceiver onFile={fromMobile} onClose={() => { setMobile(false); }} />;
  }

  if (!path) {
    return (
      <div className="flex h-[300px] flex-col items-center justify-center gap-3 rounded-xl border-2 border-dashed border-line-strong bg-surface-2 text-center">
        <Icon d={ICONS.upload} size={26} className="text-accent-text" />
        <p className="text-sm font-semibold">{t("sig.import_title")}</p>
        <p className="max-w-sm text-xs text-muted">{t("sig.import_hint")}</p>
        <button type="button" onClick={() => void pick()} className="h-10 rounded-[10px] bg-accent px-5 text-sm font-semibold text-on-accent hover:bg-accent-hover">
          {t("sig.import_choose")}
        </button>
        <button type="button" onClick={() => { setMobile(true); }} className="text-[13px] font-medium text-accent-text hover:underline">
          {t("sig.import_mobile")}
        </button>
      </div>
    );
  }

  return (
    <div className="flex flex-col gap-3">
      <div className="grid grid-cols-2 gap-3">
        <div className="flex flex-col gap-1.5">
          <span className="text-xs font-medium text-muted">{t("sig.import_crop")}</span>
          <div
            ref={frame}
            className="relative h-[190px] cursor-crosshair touch-none overflow-hidden rounded-xl border border-line bg-white"
            onPointerDown={(e) => {
              e.currentTarget.setPointerCapture(e.pointerId);
              drag.current = rel(e);
            }}
            onPointerUp={(e) => {
              const start = drag.current;
              drag.current = null;
              if (!start) return;
              const end = rel(e);
              const box: Crop = [Math.min(start.x, end.x), Math.min(start.y, end.y), Math.abs(end.x - start.x), Math.abs(end.y - start.y)];
              setCrop(box[2] > 0.03 && box[3] > 0.03 ? box : null);
            }}
          >
            {preview && <img src={preview} alt="" className="pointer-events-none h-full w-full object-fill" draggable={false} />}
            {crop && (
              <div
                className="pointer-events-none absolute border-2 border-accent bg-accent/10"
                style={{ left: `${crop[0] * 100}%`, top: `${crop[1] * 100}%`, width: `${crop[2] * 100}%`, height: `${crop[3] * 100}%` }}
              />
            )}
          </div>
        </div>
        <div className="flex flex-col gap-1.5">
          <span className="text-xs font-medium text-muted">{t("sig.import_result")}</span>
          <div className="flex h-[190px] items-center justify-center rounded-xl border border-line bg-white p-3">
            {svg ? (
              <img src={svgDataUrl(svg, color)} alt={t("sig.import_result")} className="max-h-full max-w-full" />
            ) : (
              <p className="px-4 text-center text-xs text-danger">{error ?? "…"}</p>
            )}
          </div>
        </div>
      </div>
      <div className="flex flex-wrap items-center gap-4 text-[13px]">
        <label className="flex items-center gap-2">
          {t("sig.threshold")}
          <input
            type="range"
            min={40}
            max={250}
            value={threshold ?? 128}
            onChange={(e) => {
              setThreshold(Number(e.target.value));
            }}
            className="w-40 accent-[var(--accent)]"
          />
        </label>
        {busy && <span className="size-3.5 animate-spin rounded-full border-2 border-line-strong border-t-accent" aria-hidden="true" />}
        {crop && (
          <button type="button" onClick={() => { setCrop(null); }} className="text-accent-text hover:underline">
            {t("sig.import_reset_crop")}
          </button>
        )}
        <button type="button" onClick={() => void pick()} className="ml-auto text-accent-text hover:underline">
          {t("sig.import_other")}
        </button>
      </div>
    </div>
  );
}
