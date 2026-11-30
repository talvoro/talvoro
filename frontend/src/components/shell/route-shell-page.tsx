import type { ParseKeys } from "i18next";
import type { LucideIcon } from "lucide-react";
import { useTranslation } from "react-i18next";

import { EmptyState } from "./empty-state";
import { PageHeader } from "./page-header";
import type { PageMeta } from "./page-meta";

type RouteShellPageProps = {
  testId: `page-${string}`;
  titleKey: ParseKeys;
  icon: LucideIcon;
  /** The `<route>.empty.title` and `<route>.empty.description` keys. */
  emptyTitleKey: ParseKeys;
  emptyDescriptionKey: ParseKeys;
};

/** A route shell: the page heading and one empty state, with no feature logic yet (spec section 11). */
export function RouteShellPage({ testId, titleKey, icon, emptyTitleKey, emptyDescriptionKey }: RouteShellPageProps) {
  const { t } = useTranslation();

  return (
    <div data-testid={testId}>
      <PageHeader title={t(titleKey)} />
      <EmptyState icon={icon} title={t(emptyTitleKey)} description={t(emptyDescriptionKey)} />
    </div>
  );
}

/** Breadcrumb and `document.title` data for a Workspace route. */
export function workspacePage(titleKey: ParseKeys): PageMeta {
  return { titleKey, groupKey: "nav.groups.workspace" };
}
