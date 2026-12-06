import { createFileRoute } from "@tanstack/react-router";

import { PortalPage } from "@/components/privacy/portal-page";

/**
 * `notice`: why the request form shows, above it: the candidate signed out, or their portal
 * session ended while they used the portal. Or, above the portal home, that another candidate
 * signed in to this browser while a page showed the earlier one.
 */
export type PortalSearch = { notice?: PortalSearchNotice };
export type PortalSearchNotice = "signed-out" | "session-ended" | "candidate-changed";

const PORTAL_SEARCH_NOTICES: readonly PortalSearchNotice[] = ["signed-out", "session-ended", "candidate-changed"];

function isPortalSearchNotice(value: unknown): value is PortalSearchNotice {
  return PORTAL_SEARCH_NOTICES.some((notice) => notice === value);
}

export const Route = createFileRoute("/privacy/$organizationSlug/")({
  validateSearch: (search: Record<string, unknown>): PortalSearch =>
    isPortalSearchNotice(search.notice) ? { notice: search.notice } : {},
  staticData: { page: { titleKey: "privacy.home.title" } },
  component: PortalPage,
});
