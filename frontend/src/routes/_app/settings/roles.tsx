import { createFileRoute } from "@tanstack/react-router";

import { RouteShellPage, shellPage } from "@/components/shell/route-shell-page";

const page = shellPage("settings.roles");

export const Route = createFileRoute("/_app/settings/roles")({
  staticData: { page: page.meta },
  component: () => <RouteShellPage page={page} />,
});
