import { Link } from "@tanstack/react-router";

type AuthLinkProps = {
  to: "/auth/sign-in" | "/auth/sign-up" | "/auth/forgot-password";
  testId: string;
  children: string;
};

/** A cross-link between the auth pages (AC-A4). */
export function AuthLink({ to, testId, children }: AuthLinkProps) {
  return (
    <Link
      to={to}
      data-testid={testId}
      className="text-foreground focus-visible:ring-ring/50 rounded-sm font-medium underline-offset-4 outline-hidden hover:underline focus-visible:ring-[3px]"
    >
      {children}
    </Link>
  );
}
