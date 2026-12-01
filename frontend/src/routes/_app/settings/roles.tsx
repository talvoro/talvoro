import { createFileRoute } from "@tanstack/react-router";

import { RolesPage } from "@/components/roles/roles-page";
import { RequireAccess } from "@/components/shell/forbidden-page";
import { settingsPage } from "@/components/shell/route-shell-page";

const page = settingsPage("nav-settings-roles");

export const Route = createFileRoute("/_app/settings/roles")({
  staticData: { page: page.meta },
  component: () => (
    <RequireAccess access={page.item.access}>
      <RolesPage />
    </RequireAccess>
  ),
});
