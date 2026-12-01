import { createFileRoute } from "@tanstack/react-router";

import { LayoutGrid } from "lucide-react";
import { useTranslation } from "react-i18next";

import { ActiveUnitCard } from "@/components/business-units/active-unit-card";
import { EmptyState } from "@/components/shell/empty-state";
import { PageHeader } from "@/components/shell/page-header";

export const Route = createFileRoute("/_app/")({
  staticData: { page: { titleKey: "nav.overview", groupKey: "nav.groups.workspace" } },
  component: OverviewPage,
});

function OverviewPage() {
  const { t } = useTranslation();

  return (
    <div data-testid="page-overview">
      <PageHeader title={t("nav.overview")} />
      <div className="mb-6">
        <ActiveUnitCard />
      </div>
      <EmptyState icon={LayoutGrid} title={t("overview.empty.title")} description={t("overview.empty.description")} />
    </div>
  );
}
