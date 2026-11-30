import { createFileRoute } from "@tanstack/react-router";

import { ShieldCheck } from "lucide-react";

import { RouteShellPage } from "@/components/shell/route-shell-page";
import { settingsPage } from "@/components/shell/settings-nav";

export const Route = createFileRoute("/_app/settings/roles")({
  staticData: { page: settingsPage("nav.settingsRoles") },
  component: () => (
    <RouteShellPage
      testId="page-settings-roles"
      titleKey="nav.settingsRoles"
      icon={ShieldCheck}
      emptyTitleKey="settings.roles.empty.title"
      emptyDescriptionKey="settings.roles.empty.description"
    />
  ),
});
