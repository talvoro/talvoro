import { Link } from "@tanstack/react-router";

import type { ParseKeys } from "i18next";
import { useTranslation } from "react-i18next";

import { SETTINGS_SUB_NAV } from "./nav-items";
import type { PageMeta } from "./page-meta";

// The current item is marked with a neutral surface and weight; Signal Teal stays in the sidebar.
const SUB_NAV_LINK_CLASSES =
  "text-muted-foreground hover:bg-secondary hover:text-secondary-foreground focus-visible:ring-ring flex h-8 items-center gap-2 rounded-md px-2 text-sm outline-hidden focus-visible:ring-2 aria-[current=page]:bg-secondary aria-[current=page]:font-medium aria-[current=page]:text-foreground";

/** The Team and Roles sub-nav, rendered once by the settings layout for every settings page (AC-R3). */
export function SettingsNav() {
  const { t } = useTranslation();

  return (
    <nav aria-label={t("settings.navLabel")} data-testid="settings-subnav">
      <ul className="flex flex-row gap-1 md:flex-col">
        {SETTINGS_SUB_NAV.map((item) => {
          const Icon = item.icon;
          return (
            <li key={item.testId}>
              <Link to={item.to} data-testid={item.testId} className={SUB_NAV_LINK_CLASSES}>
                <Icon size={16} strokeWidth={1.75} aria-hidden="true" />
                <span>{t(item.labelKey)}</span>
              </Link>
            </li>
          );
        })}
      </ul>
    </nav>
  );
}

/** Breadcrumb and `document.title` data for a settings route. */
export function settingsPage(titleKey: ParseKeys): PageMeta {
  return { titleKey, groupKey: "nav.settings" };
}
