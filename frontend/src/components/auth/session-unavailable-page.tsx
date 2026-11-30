import { useRouter } from "@tanstack/react-router";

import { RotateCw } from "lucide-react";
import { useTranslation } from "react-i18next";

import { Button } from "@/components/ui/button";

import { AuthCard } from "./auth-card";
import { AuthLayout } from "./auth-layout";

const PAGE = { titleKey: "errors.unavailable.title" } as const;

/**
 * Shown instead of an app page when the API could not say whether the user is signed in (it is
 * down or unreachable). It never shows signed-in content and never sends the user to sign-in.
 */
export function SessionUnavailablePage() {
  const { t } = useTranslation();
  const router = useRouter();

  return (
    <AuthLayout page={PAGE}>
      <AuthCard
        testId="page-session-unavailable"
        title={t("errors.unavailable.title")}
        description={t("errors.unavailable.description")}
      >
        <Button
          type="button"
          variant="outline"
          data-testid="session-retry"
          className="w-full"
          onClick={() => void router.invalidate()}
        >
          <RotateCw size={16} strokeWidth={1.75} aria-hidden="true" />
          {t("errors.unavailable.retry")}
        </Button>
      </AuthCard>
    </AuthLayout>
  );
}
