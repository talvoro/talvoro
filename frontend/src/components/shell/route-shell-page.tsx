import { useTranslation } from "react-i18next";

import { EmptyState } from "./empty-state";
import { type NavItem, SETTINGS_SUB_NAV, WORKSPACE_NAV } from "./nav-items";
import { PageHeader } from "./page-header";
import type { PageMeta } from "./page-meta";

/** The slug of a route shell: also the prefix of its `<slug>.empty.*` translation keys. */
export type ShellPageSlug =
  | "jobs"
  | "candidates"
  | "pipeline"
  | "interviews"
  | "inbox"
  | "documents"
  | "settings.team"
  | "settings.roles";

/** Everything a route shell renders, derived from its slug and the nav item that links to it. */
export type ShellPage = {
  slug: ShellPageSlug;
  item: NavItem;
  meta: PageMeta;
};

/**
 * Looks up the nav item of a route shell, so the label, icon, and breadcrumb are declared once in
 * `nav-items.ts`. `settings.team` maps to the `nav-settings-team` item.
 */
export function shellPage(slug: ShellPageSlug): ShellPage {
  const isSettings = slug.startsWith("settings.");
  const testId = `nav-${slug.replace(".", "-")}`;
  const item = (isSettings ? SETTINGS_SUB_NAV : WORKSPACE_NAV).find((navItem) => navItem.testId === testId);
  if (!item) {
    throw new Error(`No nav item ${testId} for the route shell ${slug}`);
  }
  return {
    slug,
    item,
    meta: { titleKey: item.labelKey, groupKey: isSettings ? "nav.settings" : "nav.groups.workspace" },
  };
}

/** A route shell: the page heading and one empty state, with no feature logic yet (spec section 11). */
export function RouteShellPage({ page }: { page: ShellPage }) {
  const { t } = useTranslation();
  const { slug, item } = page;

  return (
    <div data-testid={`page-${slug.replace(".", "-")}`}>
      <PageHeader title={t(item.labelKey)} />
      <EmptyState icon={item.icon} title={t(`${slug}.empty.title`)} description={t(`${slug}.empty.description`)} />
    </div>
  );
}
