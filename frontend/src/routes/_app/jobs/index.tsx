import { createFileRoute } from "@tanstack/react-router";

import { JobsPage } from "@/components/jobs/jobs-page";
import { RequireAccess } from "@/components/shell/forbidden-page";
import { shellPage } from "@/components/shell/route-shell-page";
import { JOB_STATUSES, type JobStatus } from "@/lib/jobs/api";

const page = shellPage("jobs");

/** `status`: only jobs in this status; anything else shows every job. */
export type JobsSearch = { status?: JobStatus };

export const Route = createFileRoute("/_app/jobs/")({
  validateSearch: (search: Record<string, unknown>): JobsSearch => {
    const status = JOB_STATUSES.find((value) => value === search.status);
    return status ? { status } : {};
  },
  staticData: { page: page.meta },
  component: JobsRoute,
});

function JobsRoute() {
  const { status } = Route.useSearch();
  const navigate = Route.useNavigate();
  return (
    <RequireAccess access={page.item.access}>
      <JobsPage
        status={status}
        onStatusChange={(next) => void navigate({ search: next ? { status: next } : {}, replace: true })}
      />
    </RequireAccess>
  );
}
