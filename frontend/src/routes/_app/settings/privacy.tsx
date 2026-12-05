import { createFileRoute } from "@tanstack/react-router";

import { PrivacyRegisterPage } from "@/components/candidates/privacy-register-page";
import { RequireAccess } from "@/components/shell/forbidden-page";
import { settingsPage } from "@/components/shell/route-shell-page";

const page = settingsPage("nav-settings-privacy");

export const Route = createFileRoute("/_app/settings/privacy")({
  staticData: { page: page.meta },
  component: () => (
    <RequireAccess access={page.item.access}>
      <PrivacyRegisterPage />
    </RequireAccess>
  ),
});
