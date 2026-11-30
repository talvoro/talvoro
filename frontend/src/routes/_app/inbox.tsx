import { createFileRoute } from "@tanstack/react-router";

import { Inbox } from "lucide-react";

import { RouteShellPage, workspacePage } from "@/components/shell/route-shell-page";

export const Route = createFileRoute("/_app/inbox")({
  staticData: { page: workspacePage("nav.inbox") },
  component: () => (
    <RouteShellPage
      testId="page-inbox"
      titleKey="nav.inbox"
      icon={Inbox}
      emptyTitleKey="inbox.empty.title"
      emptyDescriptionKey="inbox.empty.description"
    />
  ),
});
