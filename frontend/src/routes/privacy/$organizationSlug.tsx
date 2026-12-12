import { useEffect } from "react";

import { useQueryClient } from "@tanstack/react-query";
import { createFileRoute, Outlet, useMatches } from "@tanstack/react-router";

import { AuthLayout } from "@/components/auth/auth-layout";
import type { PageMeta } from "@/components/shell/page-meta";
import { endPortalSession } from "@/lib/portal";
import { subscribePortalSessionChanges } from "@/lib/portal-session";

const FALLBACK_PAGE: PageMeta = { titleKey: "privacy.home.title" };

/**
 * The candidate privacy portal, `/privacy/{organization_slug}/*` (consent, privacy, and AI audit
 * spec §7.3): public pages in the auth layout, outside the app shell. A candidate is not a staff
 * user, so no staff session is read here; the wordmark leads back to the portal.
 *
 * The portal cookie is shared by every tab: when another tab signs in, signs out, or erases, this
 * one drops what it loaded and reads it again for the session there is now.
 */
export const Route = createFileRoute("/privacy/$organizationSlug")({
  component: PortalRouteLayout,
});

function PortalRouteLayout() {
  const { organizationSlug } = Route.useParams();
  const queryClient = useQueryClient();
  useEffect(() => subscribePortalSessionChanges(() => endPortalSession(queryClient)), [queryClient]);
  const page = useMatches({
    select: (matches) => matches.findLast((match) => match.staticData.page)?.staticData.page ?? FALLBACK_PAGE,
  });

  return (
    <AuthLayout page={page} portalOrganizationSlug={organizationSlug}>
      <Outlet />
    </AuthLayout>
  );
}
