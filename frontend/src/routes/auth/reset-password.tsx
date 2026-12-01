import { createFileRoute } from "@tanstack/react-router";

import { ResetPasswordPage } from "@/components/auth/reset-password-page";

// The token is in the URL fragment, which the page reads itself (`link-token.ts`): the route takes
// no search parameters, so a token pasted into the query string is never read or kept.
export const Route = createFileRoute("/auth/reset-password")({
  staticData: { page: { titleKey: "auth.resetPassword.title" } },
  component: ResetPasswordPage,
});
