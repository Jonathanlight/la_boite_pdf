import { useTranslation } from "react-i18next";

import type { OptionsProps } from "../registry";

export interface MergeOptionsValue {
  bookmarks: boolean;
  rotations: number[];
}

export const MERGE_DEFAULTS: MergeOptionsValue = { bookmarks: true, rotations: [] };

/** Réglages de la fusion. L'ordre et la rotation par fichier se règlent
 *  directement sur les vignettes des fichiers. */
export function MergeOptions({ value, onChange, files }: OptionsProps<MergeOptionsValue>) {
  const { t } = useTranslation();
  return (
    <div className="flex flex-col gap-4 text-[13px]">
      <p className="text-muted">{t("merge.order_hint", { count: files.length })}</p>
      <label className="flex items-start gap-2">
        <input type="checkbox" checked={value.bookmarks} onChange={(e) => { onChange({ ...value, bookmarks: e.target.checked }); }} className="mt-0.5 size-4" />
        <span>
          {t("merge.bookmarks")}
          <span className="block text-xs text-muted">{t("merge.bookmarks_hint")}</span>
        </span>
      </label>
    </div>
  );
}
