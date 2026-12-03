import { useEffect, useMemo, useRef, useState } from "react";
import { useTranslation } from "react-i18next";

import { Icon, ICONS } from "@/components/Icon";
import { bridge, isErrorPayload } from "@/lib/bridge";
import { useUi } from "@/stores/ui";
import { CATALOG, isAvailable, type ToolEntry } from "@/tools/catalog";
import { isImagePath, PDF_OR_IMAGES } from "@/tools/registry";

const TINTS: Record<ToolEntry["category"], string> = {
  workflow: "bg-accent-soft text-accent-text",
  organize: "bg-accent-soft text-accent-text",
  optimize: "bg-success-soft text-success",
  convert: "bg-warning-soft text-warning",
  edit: "bg-sunken text-ink",
  security: "bg-danger-soft text-danger",
  intelligence: "bg-sunken text-muted",
};

function normalize(s: string) {
  return s.normalize("NFD").replace(/\p{Diacritic}/gu, "").toLowerCase();
}

export function Home() {
  const { t } = useTranslation();
  const { category, query, setQuery, go, addRecent, opened, setOpened, prefs } = useUi();
  const search = useRef<HTMLInputElement>(null);
  const [openError, setOpenError] = useState<string | null>(null);

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === "k") {
        e.preventDefault();
        search.current?.focus();
      }
    };
    window.addEventListener("keydown", onKey);
    return () => {
      window.removeEventListener("keydown", onKey);
    };
  }, []);

  const tools = useMemo(() => {
    const q = normalize(query.trim());
    return CATALOG.filter((tool) => !tool.featured || category === "security" || query.trim())
      .filter((tool) => category === "all" || tool.category === category)
      .filter(
        (tool) =>
          !q ||
          normalize(`${t(`tools.${tool.id}.name`)} ${t(`tools.${tool.id}.description`)}`).includes(q),
      );
  }, [category, query, t]);

  const showFeatured = !query.trim() && category === "all";

  const openIn = async (screen: "sign" | "organize" | "edit" | "forms" | "redact") => {
    // Signer et Modifier acceptent aussi une image : elle est d'abord mise en page dans un PDF temporaire.
    const takesImages = screen === "sign" || screen === "edit";
    const [file] = await bridge.pickFiles(takesImages ? PDF_OR_IMAGES : ["pdf"], false);
    if (!file) return;
    setOpenError(null);
    if (takesImages && isImagePath(file)) {
      try {
        go({ name: screen, path: await bridge.imageToPdf(file) });
      } catch (e) {
        setOpenError(isErrorPayload(e) ? t(`errors.${e.code}`, { defaultValue: e.message }) : String(e));
      }
      return;
    }
    addRecent(file);
    go({ name: screen, path: file });
  };
  const openForSigning = () => openIn("sign");
  /** Comparer : deux fichiers, l'ancienne version d'abord. */
  const openCompare = async () => {
    const files = await bridge.pickFiles(["pdf"], true);
    const [oldPath, second] = files;
    let newPath = second;
    if (oldPath && !newPath) [newPath] = await bridge.pickFiles(["pdf"], false);
    if (oldPath && newPath) {
      addRecent(oldPath);
      addRecent(newPath);
      go({ name: "compare", oldPath, newPath });
    }
  };

  return (
    <main className="flex min-w-0 flex-1 flex-col gap-6 overflow-y-auto px-9 py-7">
      <div className="flex items-center gap-4">
        <h1 className="text-2xl font-bold tracking-tight">
          {category === "all" ? t("home.title_all") : t(`categories.${category}`)}
        </h1>
        <label className="ml-auto flex h-[38px] w-80 items-center gap-2 rounded-[10px] border border-line-strong bg-surface px-3 text-sm text-subtle focus-within:border-accent">
          <Icon d={ICONS.search} size={16} />
          <span className="sr-only">{t("home.search_label")}</span>
          <input
            ref={search}
            type="search"
            value={query}
            onChange={(e) => {
              setQuery(e.target.value);
            }}
            placeholder={t("home.search")}
            className="min-w-0 flex-1 bg-transparent text-ink outline-none placeholder:text-subtle"
          />
          <kbd className="rounded-[5px] border border-line-strong px-1.5 py-0.5 font-sans text-[11px]">⌘K</kbd>
        </label>
      </div>

      {openError && <p role="alert" className="rounded-[10px] bg-danger-soft px-4 py-3 text-[13px] text-danger">{openError}</p>}

      {opened.length > 0 && (
        <section aria-label={t("home.opened_title")} className="animate-in flex flex-wrap items-center gap-2 rounded-xl border border-accent/40 bg-accent-soft px-4 py-3 text-[13px]">
          <span className="mr-2 font-semibold text-accent-text">
            {opened.length === 1 ? t("home.opened_one", { name: opened[0]?.split(/[\\/]/).pop() ?? "" }) : t("home.opened_many", { count: opened.length })}
          </span>
          {(["sign", "edit", "organize"] as const).map((a) => (
            <button key={a} type="button" onClick={() => { const [f] = opened; setOpened([]); if (f) go({ name: a, path: f }); }} className="h-8 rounded-lg bg-surface px-3 font-medium shadow-card hover:bg-sunken">
              {t(`tools.${a}.name`)}
            </button>
          ))}
          {(["compress", "merge", "pdf_to_word", "protect"] as const).map((a) => (
            <button key={a} type="button" onClick={() => { const files = opened; setOpened([]); go({ name: "tool", toolId: a, files }); }} className="h-8 rounded-lg bg-surface px-3 font-medium shadow-card hover:bg-sunken">
              {t(`tools.${a}.name`)}
            </button>
          ))}
          <button type="button" aria-label={t("home.opened_dismiss")} onClick={() => { setOpened([]); }} className="ml-auto flex size-8 items-center justify-center rounded-lg hover:bg-surface">
            <Icon d={ICONS.close} size={14} />
          </button>
        </section>
      )}

      {showFeatured && (
        <button
          type="button"
          onClick={() => void openForSigning()}
          className="animate-in group flex items-center gap-7 rounded-2xl bg-feature px-7 py-6 text-left text-white transition-transform hover:-translate-y-px"
        >
          <svg width="76" height="76" viewBox="0 0 76 76" aria-hidden="true" className="shrink-0">
            <rect x="8" y="4" width="52" height="66" rx="6" fill="#FFFFFF" />
            <path d="M18 22h28M18 30h20" stroke="#C3C6D0" strokeWidth="3" strokeLinecap="round" />
            <path
              d="M18 52c6-12 11-12 11-3s-4 11 2 5 7-10 10-4 5 2 12-3"
              fill="none"
              stroke="#7F8EF5"
              strokeWidth="3.5"
              strokeLinecap="round"
              strokeLinejoin="round"
            />
            <path d="M16 60h40" stroke="#C3C6D0" strokeWidth="2" strokeDasharray="3 3" />
          </svg>
          <span className="flex flex-col gap-1.5">
            <span className="text-xs font-semibold uppercase tracking-wider text-[#A9B2F7]">
              {t("home.featured")}
            </span>
            <span className="text-[22px] font-bold tracking-tight">{t("tools.sign.name")}</span>
            <span className="max-w-[520px] text-sm leading-relaxed text-feature-muted">
              {t("tools.sign.description")}
            </span>
          </span>
          <span className="ml-auto shrink-0 rounded-[10px] bg-white px-[18px] py-[11px] text-sm font-semibold text-[#17181C] transition-colors group-hover:bg-[#E9ECFC]">
            {t("home.open_pdf")}
          </span>
        </button>
      )}

      {tools.length === 0 ? (
        <p className="py-16 text-center text-sm text-muted">{t("home.no_results", { q: query })}</p>
      ) : (
        <ul className="grid grid-cols-[repeat(auto-fill,minmax(220px,1fr))] gap-3">
          {tools.map((tool, i) => {
            // L'assistant sert aussi les services en ligne : jamais grisé.
            const disabledAi = tool.category === "intelligence" && tool.id !== "assistant" && !prefs.intelligence;
            const available = isAvailable(tool.id) && !disabledAi;
            return (
              <li key={tool.id} className="animate-in" style={{ animationDelay: `${Math.min(i, 12) * 15}ms` }}>
                <button
                  type="button"
                  onClick={() => {
                    if (tool.id === "sign") void openForSigning();
                    else if (tool.id === "organize" || tool.id === "edit" || tool.id === "forms" || tool.id === "redact") void openIn(tool.id);
                    else if (tool.id === "html_to_pdf") go({ name: "html" });
                    else if (tool.id === "compare") void openCompare();
                    else if (tool.id === "workflows") go({ name: "workflows" });
                    else if (tool.id === "scan") go({ name: "scan" });
                    else if (tool.id === "assistant") go({ name: "assistant", path: null });
                    else go({ name: "tool", toolId: tool.id });
                  }}
                  className={`flex h-full min-h-24 w-full flex-col gap-2.5 rounded-xl border border-line bg-surface p-4 text-left transition-all hover:-translate-y-px hover:border-line-strong hover:shadow-card ${
                    available ? "" : "opacity-60"
                  }`}
                >
                  <span className="flex w-full items-start">
                    <span className={`flex size-[34px] items-center justify-center rounded-[9px] ${TINTS[tool.category]}`}>
                      <Icon d={tool.icon} size={18} />
                    </span>
                    {!available && (
                      <span className="ml-auto rounded-full bg-sunken px-2 py-0.5 text-[11px] font-medium text-muted">
                        {disabledAi && isAvailable(tool.id) ? t("home.disabled") : t("home.soon", { n: tool.milestone })}
                      </span>
                    )}
                  </span>
                  <span className="flex flex-col gap-0.5">
                    <span className="text-sm font-semibold">{t(`tools.${tool.id}.name`)}</span>
                    <span className="text-xs leading-snug text-muted">{t(`tools.${tool.id}.description`)}</span>
                  </span>
                </button>
              </li>
            );
          })}
        </ul>
      )}
    </main>
  );
}
