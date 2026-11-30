import { createFileRoute } from "@tanstack/react-router";

import { KanbanSquare } from "lucide-react";

import { RouteShellPage, workspacePage } from "@/components/shell/route-shell-page";

export const Route = createFileRoute("/_app/pipeline")({
  staticData: { page: workspacePage("nav.pipeline") },
  component: () => (
    <RouteShellPage
      testId="page-pipeline"
      titleKey="nav.pipeline"
      icon={KanbanSquare}
      emptyTitleKey="pipeline.empty.title"
      emptyDescriptionKey="pipeline.empty.description"
    />
  ),
});
