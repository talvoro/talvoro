import { createFileRoute, Outlet, useMatches } from "@tanstack/react-router";

import { AuthLayout } from "@/components/auth/auth-layout";
import type { PageMeta } from "@/components/shell/page-meta";

const FALLBACK_PAGE: PageMeta = { titleKey: "privacy.home.title" };

/**
 * The candidate privacy portal, `/privacy/{organization_slug}/*` (consent, privacy, and AI audit
 * spec §7.3): public pages in the auth layout, outside the app shell. A candidate is not a staff
 * user, so no staff session is read here; the wordmark leads back to the portal.
 */
export const Route = createFileRoute("/privacy/$organizationSlug")({
  component: PortalRouteLayout,
});

function PortalRouteLayout() {
  const { organizationSlug } = Route.useParams();
  const page = useMatches({
    select: (matches) => matches.findLast((match) => match.staticData.page)?.staticData.page ?? FALLBACK_PAGE,
  });

  return (
    <AuthLayout page={page} portalOrganizationSlug={organizationSlug}>
      <Outlet />
    </AuthLayout>
  );
}
