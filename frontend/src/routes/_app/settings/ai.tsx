import { createFileRoute } from "@tanstack/react-router";

import { AiSettingsPage } from "@/components/ai-settings/ai-settings-page";
import { RequireAccess } from "@/components/shell/forbidden-page";
import { settingsPage } from "@/components/shell/route-shell-page";

const page = settingsPage("nav-settings-ai");

export const Route = createFileRoute("/_app/settings/ai")({
  staticData: { page: page.meta },
  component: () => (
    <RequireAccess access={page.item.access}>
      <AiSettingsPage />
    </RequireAccess>
  ),
});
