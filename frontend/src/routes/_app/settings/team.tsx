import { createFileRoute } from "@tanstack/react-router";

import { UsersRound } from "lucide-react";

import { RouteShellPage } from "@/components/shell/route-shell-page";
import { settingsPage } from "@/components/shell/settings-nav";

export const Route = createFileRoute("/_app/settings/team")({
  staticData: { page: settingsPage("nav.settingsTeam") },
  component: () => (
    <RouteShellPage
      testId="page-settings-team"
      titleKey="nav.settingsTeam"
      icon={UsersRound}
      emptyTitleKey="settings.team.empty.title"
      emptyDescriptionKey="settings.team.empty.description"
    />
  ),
});
