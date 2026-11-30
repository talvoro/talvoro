import { createFileRoute } from "@tanstack/react-router";

import { RouteShellPage, shellPage } from "@/components/shell/route-shell-page";

const page = shellPage("jobs");

export const Route = createFileRoute("/_app/jobs")({
  staticData: { page: page.meta },
  component: () => <RouteShellPage page={page} />,
});
