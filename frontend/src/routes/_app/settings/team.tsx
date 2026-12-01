import { createFileRoute } from "@tanstack/react-router";

import { RequireAccess } from "@/components/shell/forbidden-page";
import { settingsPage } from "@/components/shell/route-shell-page";
import { TeamPage } from "@/components/team/team-page";

const page = settingsPage("nav-settings-team");

export const Route = createFileRoute("/_app/settings/team")({
  staticData: { page: page.meta },
  component: () => (
    <RequireAccess access={page.item.access}>
      <TeamPage />
    </RequireAccess>
  ),
});
