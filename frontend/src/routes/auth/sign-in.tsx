import { createFileRoute } from "@tanstack/react-router";

import { SignInPage } from "@/components/auth/sign-in-page";

export const Route = createFileRoute("/auth/sign-in")({
  staticData: { page: { titleKey: "auth.signIn.title" } },
  component: SignInPage,
});
