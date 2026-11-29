import { Link } from "@tanstack/react-router";

import { ArrowLeft } from "lucide-react";
import { useTranslation } from "react-i18next";

import { Button } from "@/components/ui/button";

import { AppShell } from "./app-shell";
import { PageHeader } from "./page-header";
import type { PageMeta } from "./page-meta";

export const NOT_FOUND_PAGE: PageMeta = { titleKey: "errors.notFound.title" };

/** The not-found content inside the app shell layout (AC-R5). */
export function NotFoundContent() {
  const { t } = useTranslation();

  return (
    <div data-testid="page-not-found" className="flex flex-col gap-4">
      <PageHeader title={t("errors.notFound.title")} />
      <p className="text-muted-foreground text-sm">{t("errors.notFound.description")}</p>
      <div>
        <Button asChild variant="outline" size="sm">
          <Link to="/" data-testid="not-found-home-link">
            <ArrowLeft size={16} strokeWidth={1.75} aria-hidden="true" />
            {t("errors.notFound.backHome")}
          </Link>
        </Button>
      </div>
    </div>
  );
}

/** The not-found page with its own app shell, for a `notFound()` thrown outside the app layout. */
export function NotFoundPage() {
  return (
    <AppShell page={NOT_FOUND_PAGE}>
      <NotFoundContent />
    </AppShell>
  );
}
