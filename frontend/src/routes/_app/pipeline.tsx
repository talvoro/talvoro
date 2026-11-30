import { createFileRoute } from "@tanstack/react-router";

import { RouteShellPage, shellPage } from "@/components/shell/route-shell-page";

const page = shellPage("pipeline");

export const Route = createFileRoute("/_app/pipeline")({
  staticData: { page: page.meta },
  component: () => <RouteShellPage page={page} />,
});
