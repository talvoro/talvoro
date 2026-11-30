import { createFileRoute, redirect } from "@tanstack/react-router";

// `/auth` has no page of its own: it opens sign-in.
export const Route = createFileRoute("/auth/")({
  beforeLoad: () => {
    throw redirect({ to: "/auth/sign-in", replace: true });
  },
});
