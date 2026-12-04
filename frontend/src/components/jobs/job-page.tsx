import { useQuery } from "@tanstack/react-query";
import { Link } from "@tanstack/react-router";

import { ArrowLeft } from "lucide-react";
import { useTranslation } from "react-i18next";

import { NotFoundContent } from "@/components/shell/not-found-page";
import { PageHeader } from "@/components/shell/page-header";
import { QueryError, QueryLoading } from "@/components/shell/query-status";
import { Button } from "@/components/ui/button";
import { hasUnitPermission, useMe } from "@/lib/access";
import { type MeBusinessUnit, useActiveBusinessUnit } from "@/lib/active-business-unit";
import { isApiError } from "@/lib/api-client";
import { jobQueryOptions } from "@/lib/jobs/api";

import { JobDetails } from "./job-details";
import { JobEditor } from "./job-editor";
import { JobStatusBadge } from "./job-status-badge";
import { USER_CONTENT } from "./user-content";

/**
 * `/jobs/{job_id}` (job requisitions spec §9 S5 AC 2): a job of the active business unit, in the
 * editor while it is a `draft` and the user has `jobs.manage` in the unit, read-only otherwise. A
 * job of another unit or organization is not found (`404`).
 */
export function JobPage({ jobId }: { jobId: string }) {
  const { unit } = useActiveBusinessUnit();
  // One page per unit and job: switching units never shows the previous unit's job.
  return unit ? <UnitJobPage key={`${unit.id}:${jobId}`} unit={unit} jobId={jobId} /> : null;
}

function UnitJobPage({ unit, jobId }: { unit: MeBusinessUnit; jobId: string }) {
  const { t } = useTranslation();
  const me = useMe();
  const job = useQuery(jobQueryOptions(unit.id, jobId));

  if (job.isPending) {
    return (
      <div data-testid="page-job">
        <BackLink />
        <QueryLoading testId="job-loading" label={t("jobs.editor.loading")} />
      </div>
    );
  }
  if (job.isError) {
    if (isApiError(job.error) && job.error.status === 404) {
      return <NotFoundContent />;
    }
    return (
      <div data-testid="page-job">
        <BackLink />
        <QueryError
          error={job.error}
          testId="job-error"
          message={t("jobs.editor.loadFailed")}
          retryLabel={t("jobs.retry")}
          onRetry={() => void job.refetch()}
        />
      </div>
    );
  }

  const canManage = hasUnitPermission(me, unit.id, "jobs.manage");
  const editable = job.data.status === "draft" && canManage;

  return (
    <div data-testid="page-job" data-job-id={job.data.id} data-editable={editable} className="flex flex-col">
      <BackLink />
      <PageHeader
        title={
          <span className="flex flex-wrap items-center gap-3">
            <span data-testid="job-heading" {...USER_CONTENT}>
              {job.data.title}
            </span>
            <JobStatusBadge status={job.data.status} testId="job-status" />
          </span>
        }
        description={
          editable
            ? t("jobs.editor.description")
            : canManage
              ? t("jobs.editor.readOnlyNotDraft")
              : t("jobs.editor.readOnlyNoPermission")
        }
      />
      {editable ? (
        <JobEditor businessUnitId={unit.id} job={job.data} unitCurrency={unit.currency_code} />
      ) : (
        <JobDetails job={job.data} />
      )}
    </div>
  );
}

function BackLink() {
  const { t } = useTranslation();
  return (
    <div className="mb-4">
      <Button asChild variant="ghost" size="sm" className="-ml-2">
        <Link to="/jobs" data-testid="job-back">
          <ArrowLeft size={16} strokeWidth={1.75} aria-hidden="true" />
          {t("jobs.editor.back")}
        </Link>
      </Button>
    </div>
  );
}
