import type { ReactNode } from "react";

import { Info } from "lucide-react";
import { useTranslation } from "react-i18next";

type AuthCardProps = {
  testId: string;
  title: string;
  description: string;
  children: ReactNode;
  footer?: ReactNode;
};

/** The centered card around an auth form: heading, one-line description, form, and cross-links. */
export function AuthCard({ testId, title, description, children, footer }: AuthCardProps) {
  return (
    <section data-testid={testId} aria-labelledby={`${testId}-title`} className="w-full max-w-sm">
      <div className="bg-card text-card-foreground flex flex-col gap-6 rounded-md border p-6">
        <header className="flex flex-col gap-1.5">
          <h1 id={`${testId}-title`} className="font-display text-xl font-semibold tracking-tight">
            {title}
          </h1>
          <p className="text-muted-foreground text-sm">{description}</p>
        </header>
        {children}
      </div>
      {footer ? (
        <div className="text-muted-foreground mt-4 flex flex-wrap justify-center gap-x-1 text-center text-sm">
          {footer}
        </div>
      ) : null}
    </section>
  );
}

/**
 * The neutral notice a valid submit shows (AC-A3): accounts do not exist yet, so nothing is sent.
 * The live region is always in the DOM, so screen readers announce the notice when it appears.
 */
export function NotAvailableNotice({ visible }: { visible: boolean }) {
  const { t } = useTranslation();

  return (
    <div role="status" aria-live="polite">
      {visible ? (
        <p
          data-testid="auth-not-available"
          className="bg-muted text-foreground flex items-start gap-2 rounded-md border p-3 text-sm"
        >
          <Info size={16} strokeWidth={1.75} aria-hidden="true" className="text-muted-foreground mt-0.5 shrink-0" />
          <span>{t("auth.notAvailable")}</span>
        </p>
      ) : null}
    </div>
  );
}
