import { createFileRoute } from "@tanstack/react-router";

import { CalendarClock } from "lucide-react";

import { RouteShellPage, workspacePage } from "@/components/shell/route-shell-page";

export const Route = createFileRoute("/_app/interviews")({
  staticData: { page: workspacePage("nav.interviews") },
  component: () => (
    <RouteShellPage
      testId="page-interviews"
      titleKey="nav.interviews"
      icon={CalendarClock}
      emptyTitleKey="interviews.empty.title"
      emptyDescriptionKey="interviews.empty.description"
    />
  ),
});
