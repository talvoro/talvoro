import { createFileRoute } from "@tanstack/react-router";

import { Briefcase } from "lucide-react";

import { RouteShellPage, workspacePage } from "@/components/shell/route-shell-page";

export const Route = createFileRoute("/_app/jobs")({
  staticData: { page: workspacePage("nav.jobs") },
  component: () => (
    <RouteShellPage
      testId="page-jobs"
      titleKey="nav.jobs"
      icon={Briefcase}
      emptyTitleKey="jobs.empty.title"
      emptyDescriptionKey="jobs.empty.description"
    />
  ),
});
