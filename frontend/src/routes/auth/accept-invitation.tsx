import { createFileRoute } from "@tanstack/react-router";

import { AcceptInvitationPage } from "@/components/auth/accept-invitation-page";

// The token is in the URL fragment, which the page reads itself (`link-token.ts`): the route takes
// no search parameters, so a token pasted into the query string is never read or kept.
export const Route = createFileRoute("/auth/accept-invitation")({
  staticData: { page: { titleKey: "auth.acceptInvitation.title" } },
  component: AcceptInvitationPage,
});
