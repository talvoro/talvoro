import { createFileRoute } from "@tanstack/react-router";

import { JobPage } from "@/components/jobs/job-page";
import { RequireAccess } from "@/components/shell/forbidden-page";
import { shellPage } from "@/components/shell/route-shell-page";

const page = shellPage("jobs");

export const Route = createFileRoute("/_app/jobs/$jobId")({
  staticData: { page: { titleKey: "jobs.editor.pageTitle", groupKey: "nav.groups.workspace" } },
  component: JobRoute,
});

function JobRoute() {
  const { jobId } = Route.useParams();
  return (
    <RequireAccess access={page.item.access}>
      <JobPage jobId={jobId} />
    </RequireAccess>
  );
}
