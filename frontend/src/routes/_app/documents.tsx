import { createFileRoute } from "@tanstack/react-router";

import { FileText } from "lucide-react";

import { RouteShellPage, workspacePage } from "@/components/shell/route-shell-page";

export const Route = createFileRoute("/_app/documents")({
  staticData: { page: workspacePage("nav.documents") },
  component: () => (
    <RouteShellPage
      testId="page-documents"
      titleKey="nav.documents"
      icon={FileText}
      emptyTitleKey="documents.empty.title"
      emptyDescriptionKey="documents.empty.description"
    />
  ),
});
