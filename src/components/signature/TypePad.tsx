import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";

import { HAND_FONTS, textToSvg } from "@/lib/signature/fonts";

/** Nom tapé au clavier, aperçu simultané dans toutes les polices. */
export function TypePad({
  color,
  initialName,
  onChange,
}: {
  color: string;
  initialName: string;
  onChange: (svg: string | null, name: string) => void;
}) {
  const { t } = useTranslation();
  const [name, setName] = useState(initialName);
  const [font, setFont] = useState(HAND_FONTS[0]?.id ?? "caveat");

  useEffect(() => {
    let alive = true;
    const timer = window.setTimeout(() => {
      void textToSvg(name, font).then((svg) => {
        if (alive) onChange(svg, name);
      });
    }, 120);
    return () => {
      alive = false;
      window.clearTimeout(timer);
    };
  }, [name, font, onChange]);

  return (
    <div className="flex flex-col gap-3">
      <label className="flex flex-col gap-1.5 text-[13px] font-semibold">
        {t("sig.your_name")}
        <input
          value={name}
          autoFocus
          maxLength={60}
          onChange={(e) => {
            setName(e.target.value);
          }}
          className="h-10 rounded-[10px] border border-line-strong bg-surface px-3 text-[15px] font-normal outline-none focus:border-accent"
        />
      </label>
      <div role="radiogroup" aria-label={t("sig.font")} className="grid max-h-[260px] grid-cols-2 gap-2.5 overflow-y-auto p-0.5">
        {HAND_FONTS.map((f) => (
          <button
            key={f.id}
            type="button"
            role="radio"
            aria-checked={font === f.id}
            aria-label={f.label}
            onClick={() => {
              setFont(f.id);
            }}
            className={`flex h-[72px] items-center justify-center overflow-hidden rounded-xl bg-white px-3 transition-colors ${
              font === f.id ? "border-2 border-accent" : "border border-line hover:border-line-strong"
            }`}
            style={{ fontFamily: `"${f.family}", cursive`, fontSize: 26 * f.scale, color }}
          >
            <span className="truncate">{name || t("sig.your_name")}</span>
          </button>
        ))}
      </div>
    </div>
  );
}
