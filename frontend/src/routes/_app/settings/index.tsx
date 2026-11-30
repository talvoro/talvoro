import { createFileRoute, redirect } from "@tanstack/react-router";

// `/settings` has no page of its own: it opens the first settings page (AC-R3).
export const Route = createFileRoute("/_app/settings/")({
  beforeLoad: () => {
    throw redirect({ to: "/settings/team", replace: true });
  },
});
