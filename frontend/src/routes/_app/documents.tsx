import { createFileRoute } from "@tanstack/react-router";

import { RouteShellPage, shellPage } from "@/components/shell/route-shell-page";

const page = shellPage("documents");

export const Route = createFileRoute("/_app/documents")({
  staticData: { page: page.meta },
  component: () => <RouteShellPage page={page} />,
});
