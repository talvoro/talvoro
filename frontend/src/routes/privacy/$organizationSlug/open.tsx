import { createFileRoute } from "@tanstack/react-router";

import { PortalOpenPage } from "@/components/privacy/portal-open-page";

// The token is in the URL fragment, which the page reads itself (`link-token.ts`): the route takes
// no search parameters, so a token pasted into the query string is never read or kept.
export const Route = createFileRoute("/privacy/$organizationSlug/open")({
  staticData: { page: { titleKey: "privacy.open.title" } },
  component: PortalOpenPage,
});
