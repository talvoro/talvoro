import { createFileRoute } from "@tanstack/react-router";

import { Users } from "lucide-react";

import { RouteShellPage, workspacePage } from "@/components/shell/route-shell-page";

export const Route = createFileRoute("/_app/candidates")({
  staticData: { page: workspacePage("nav.candidates") },
  component: () => (
    <RouteShellPage
      testId="page-candidates"
      titleKey="nav.candidates"
      icon={Users}
      emptyTitleKey="candidates.empty.title"
      emptyDescriptionKey="candidates.empty.description"
    />
  ),
});
