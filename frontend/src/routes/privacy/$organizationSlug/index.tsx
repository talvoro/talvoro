import { createFileRoute } from "@tanstack/react-router";

import { PortalPage } from "@/components/privacy/portal-page";

/** `notice`: a confirmation to show above the request form, such as after signing out. */
export type PortalSearch = { notice?: "signed-out" };

export const Route = createFileRoute("/privacy/$organizationSlug/")({
  validateSearch: (search: Record<string, unknown>): PortalSearch =>
    search.notice === "signed-out" ? { notice: "signed-out" } : {},
  staticData: { page: { titleKey: "privacy.home.title" } },
  component: PortalPage,
});
