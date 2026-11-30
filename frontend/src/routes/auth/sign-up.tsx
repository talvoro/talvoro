import { createFileRoute } from "@tanstack/react-router";

import { SignUpPage } from "@/components/auth/sign-up-page";

export const Route = createFileRoute("/auth/sign-up")({
  staticData: { page: { titleKey: "auth.signUp.title" } },
  component: SignUpPage,
});
