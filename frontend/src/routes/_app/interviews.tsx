import { createFileRoute } from "@tanstack/react-router";

import { RouteShellPage, shellPage } from "@/components/shell/route-shell-page";

const page = shellPage("interviews");

export const Route = createFileRoute("/_app/interviews")({
  staticData: { page: page.meta },
  component: () => <RouteShellPage page={page} />,
});
