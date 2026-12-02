import { useState } from "react";
import { useTranslation } from "react-i18next";

import { CATALOG, CATEGORY_ORDER } from "@/tools/catalog";
import { baseName, useUi, type ThemePref } from "@/stores/ui";

import { Icon, ICONS } from "./Icon";
import { AboutDialog } from "./AboutDialog";
import { PrefsDialog } from "./PrefsDialog";
import { Logo } from "./Logo";

const THEMES: { value: ThemePref; icon: string }[] = [
  { value: "system", icon: ICONS.monitor },
  { value: "light", icon: ICONS.sun },
  { value: "dark", icon: ICONS.moon },
];

export function Sidebar() {
  const { t } = useTranslation();
  const { category, setCategory, screen, recents, go, addRecent, theme, setTheme } = useUi();
  const [prefsOpen, setPrefsOpen] = useState(false);
  const [aboutOpen, setAboutOpen] = useState(false);

  const counts = Object.fromEntries(
    CATEGORY_ORDER.map((c) => [
      c,
      c === "all" ? CATALOG.length : CATALOG.filter((tool) => tool.category === c).length,
    ]),
  );

  return (
    <nav
      aria-label={t("nav.main")}
      className="flex w-[232px] shrink-0 flex-col gap-5 border-r border-line bg-sidebar px-3.5 py-4"
    >
      <button
        type="button"
        onClick={() => {
          go({ name: "home" });
        }}
        className="flex items-center gap-2.5 rounded-lg px-2 py-1.5 text-left"
      >
        <Logo size={28} />
        <span className="text-[15px] font-bold tracking-tight">{t("app.name")}</span>
      </button>

      <ul className="flex flex-col gap-0.5">
        {CATEGORY_ORDER.map((c) => {
          const active = screen.name === "home" && category === c;
          return (
            <li key={c}>
              <button
                type="button"
                aria-current={active ? "page" : undefined}
                onClick={() => {
                  setCategory(c);
                }}
                className={`flex w-full items-center gap-2.5 rounded-lg px-2.5 py-2 text-left text-sm transition-colors ${
                  active ? "bg-surface font-semibold shadow-card" : "hover:bg-sunken"
                }`}
              >
                {t(`categories.${c}`)}
                <span className="ml-auto text-xs text-subtle">{counts[c]}</span>
              </button>
            </li>
          );
        })}
      </ul>

      <button
        type="button"
        aria-current={screen.name === "library" ? "page" : undefined}
        onClick={() => {
          go({ name: "library" });
        }}
        className={`-mt-2 flex items-center gap-2.5 rounded-lg px-2.5 py-2 text-left text-sm transition-colors ${
          screen.name === "library" ? "bg-surface font-semibold shadow-card" : "hover:bg-sunken"
        }`}
      >
        <svg width="16" height="16" viewBox="0 0 220 76" aria-hidden="true" className="shrink-0">
          <path d="M10 52c14-30 26-38 30-26s-10 30 2 24 22-40 30-30-6 26 6 22 14-18 22-16 2 12 14 8 18-12 30-10 22 4 50 2" fill="none" stroke="currentColor" strokeWidth="14" strokeLinecap="round" />
        </svg>
        {t("vault.title")}
      </button>

      <div className="flex min-h-0 flex-col gap-1.5">
        <h2 className="px-2.5 text-[11px] font-semibold uppercase tracking-wider text-subtle">
          {t("home.recents")}
        </h2>
        {recents.length === 0 ? (
          <p className="px-2.5 text-xs leading-relaxed text-subtle">{t("home.no_recents")}</p>
        ) : (
          <ul className="flex flex-col gap-0.5 overflow-y-auto">
            {recents.map((path) => (
              <li key={path}>
                <button
                  type="button"
                  title={path}
                  onClick={() => {
                    addRecent(path);
                    go({ name: "sign", path });
                  }}
                  className="flex w-full items-center gap-2 rounded-lg px-2.5 py-1.5 text-left text-[13px] hover:bg-sunken"
                >
                  <Icon d={ICONS.file} size={14} className="shrink-0 text-subtle" />
                  <span className="truncate">{baseName(path)}</span>
                </button>
              </li>
            ))}
          </ul>
        )}
      </div>

      <div className="mt-auto flex flex-col gap-3">
        <button type="button" onClick={() => { setPrefsOpen(true); }} className="flex items-center gap-2.5 rounded-lg px-2.5 py-2 text-left text-sm hover:bg-sunken">
          <Icon d="M12 15a3 3 0 1 0 0-6 3 3 0 0 0 0 6zM19.4 15a1.7 1.7 0 0 0 .3 1.8l.1.1a2 2 0 1 1-2.8 2.8l-.1-.1a1.7 1.7 0 0 0-1.8-.3 1.7 1.7 0 0 0-1 1.5V21a2 2 0 1 1-4 0v-.1a1.7 1.7 0 0 0-1.1-1.5 1.7 1.7 0 0 0-1.8.3l-.1.1a2 2 0 1 1-2.8-2.8l.1-.1a1.7 1.7 0 0 0 .3-1.8 1.7 1.7 0 0 0-1.5-1H3a2 2 0 1 1 0-4h.1a1.7 1.7 0 0 0 1.5-1.1 1.7 1.7 0 0 0-.3-1.8l-.1-.1a2 2 0 1 1 2.8-2.8l.1.1a1.7 1.7 0 0 0 1.8.3H9a1.7 1.7 0 0 0 1-1.5V3a2 2 0 1 1 4 0v.1a1.7 1.7 0 0 0 1 1.5 1.7 1.7 0 0 0 1.8-.3l.1-.1a2 2 0 1 1 2.8 2.8l-.1.1a1.7 1.7 0 0 0-.3 1.8V9a1.7 1.7 0 0 0 1.5 1H21a2 2 0 1 1 0 4h-.1a1.7 1.7 0 0 0-1.5 1z" size={16} className="shrink-0" />
          {t("prefs.title")}
        </button>
        <PrefsDialog open={prefsOpen} onClose={() => { setPrefsOpen(false); }} />
        <AboutDialog open={aboutOpen} onClose={() => { setAboutOpen(false); }} />
        <div role="radiogroup" aria-label={t("nav.theme")} className="flex gap-1 rounded-lg bg-sunken p-1">
          {THEMES.map(({ value, icon }) => (
            <button
              key={value}
              type="button"
              role="radio"
              aria-checked={theme === value}
              aria-label={t(`nav.theme_${value}`)}
              title={t(`nav.theme_${value}`)}
              onClick={() => {
                setTheme(value);
              }}
              className={`flex h-8 flex-1 items-center justify-center rounded-md transition-colors ${
                theme === value ? "bg-surface text-ink shadow-card" : "text-subtle hover:text-ink"
              }`}
            >
              <Icon d={icon} size={15} />
            </button>
          ))}
        </div>
        <div className="flex flex-col gap-1.5 rounded-xl bg-sunken px-2.5 py-3">
          <div className="flex items-center gap-2 text-xs font-semibold">
            <Icon d={ICONS.shield} size={14} className="text-success" />
            {t("home.local_title")}
          </div>
          <p className="text-xs leading-snug text-muted">{t("home.local_body")}</p>
          <button type="button" onClick={() => { setAboutOpen(true); }} className="self-start text-xs font-medium text-accent-text hover:underline">{t("about.title")}</button>
        </div>
      </div>
    </nav>
  );
}
