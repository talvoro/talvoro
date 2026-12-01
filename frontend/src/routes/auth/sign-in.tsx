import { createFileRoute, redirect } from "@tanstack/react-router";

import { SignInPage } from "@/components/auth/sign-in-page";
import { peekSession } from "@/lib/session";

/**
 * - `redirect`: where to go after signing in. Only a same-origin path is ever used (`safeRedirectPath`).
 * - `notice`: a confirmation to show above the form, such as after a password reset.
 */
export type SignInSearch = { redirect?: string; notice?: "password-reset" };

export const Route = createFileRoute("/auth/sign-in")({
  validateSearch: (search: Record<string, unknown>): SignInSearch => ({
    ...(typeof search.redirect === "string" ? { redirect: search.redirect } : {}),
    ...(search.notice === "password-reset" ? { notice: "password-reset" as const } : {}),
  }),
  // AC 4: a signed-in user opening sign-in goes to the Overview.
  beforeLoad: async ({ context }) => {
    let session = null;
    try {
      session = await peekSession(context.queryClient);
    } catch {
      // The API is unreachable: show the form; signing in reports the problem.
    }
    if (session) {
      throw redirect({ to: "/", replace: true });
    }
  },
  staticData: { page: { titleKey: "auth.signIn.title" } },
  component: SignInPage,
});
