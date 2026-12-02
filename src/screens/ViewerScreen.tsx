/**
 * Ouverture d'un PDF (point d'entrée de « Signer »). Au J0 : visionneuse et
 * colonne de miniatures ; le panneau de signature arrive au J1.
 */
import { useCallback, useState } from "react";
import { useTranslation } from "react-i18next";

import { Icon, ICONS } from "@/components/Icon";
import { PageGrid } from "@/components/PageGrid";
import { Viewer } from "@/components/Viewer";
import { baseName, useUi } from "@/stores/ui";

export function ViewerScreen({ path }: { path: string }) {
  const { t } = useTranslation();
  const go = useUi((s) => s.go);
  const [pages, setPages] = useState(0);
  const onLoaded = useCallback((n: number) => { setPages(n); }, []);

  return (
    <div className="flex min-w-0 flex-1 flex-col">
      <header className="flex h-14 shrink-0 items-center gap-3 border-b border-line bg-surface px-4">
        <button
          type="button"
          aria-label={t("nav.back")}
          onClick={() => { go({ name: "home" }); }}
          className="flex size-9 items-center justify-center rounded-lg hover:bg-sunken"
        >
          <Icon d={ICONS.back} />
        </button>
        <div className="flex min-w-0 flex-col">
          <h1 className="truncate text-[15px] font-semibold" title={path}>{baseName(path)}</h1>
          <p className="text-xs text-subtle">
            {t("tools.sign.name")}
            {pages > 0 && ` · ${t("files.pages", { count: pages })}`}
          </p>
        </div>
      </header>
      <div className="flex min-h-0 flex-1">
        <aside aria-label={t("viewer.pages")} className="w-[184px] shrink-0 border-r border-line bg-sidebar">
          {pages > 0 && <PageGrid path={path} pageCount={pages} thumbWidth={104} />}
        </aside>
        <section className="min-w-0 flex-1">
          <Viewer path={path} onLoaded={onLoaded} />
        </section>
        <aside className="flex w-[300px] shrink-0 flex-col gap-3 border-l border-line bg-surface p-5">
          <h2 className="text-sm font-semibold">{t("tools.sign.name")}</h2>
          <p className="rounded-xl bg-sunken p-3 text-[13px] leading-relaxed text-muted">{t("viewer.sign_soon")}</p>
        </aside>
      </div>
    </div>
  );
}
