import { createFileRoute } from "@tanstack/react-router";

import { BusinessUnitsPage } from "@/components/business-units/business-units-page";
import { RequireAccess } from "@/components/shell/forbidden-page";
import { settingsPage } from "@/components/shell/route-shell-page";

const page = settingsPage("nav-settings-business-units");

export const Route = createFileRoute("/_app/settings/business-units")({
  staticData: { page: page.meta },
  component: () => (
    <RequireAccess access={page.item.access}>
      <BusinessUnitsPage />
    </RequireAccess>
  ),
});
