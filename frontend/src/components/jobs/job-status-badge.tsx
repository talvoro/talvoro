import { Badge } from "@/components/ui/badge";
import type { JobStatus } from "@/lib/jobs/api";
import { cn } from "@/lib/utils";

import { useJobLabels } from "./job-labels";

/** Open jobs stand out; drafts and pending jobs are neutral; closed and filled ones recede. */
const VARIANTS: Record<JobStatus, { variant: "default" | "secondary" | "outline"; className?: string }> = {
  draft: { variant: "outline" },
  pending_approval: { variant: "secondary" },
  open: { variant: "default" },
  closed: { variant: "outline", className: "text-muted-foreground" },
  filled: { variant: "outline", className: "text-muted-foreground" },
};

/** A job's status as a badge, with the status ID in `data-status` for tests. */
export function JobStatusBadge({ status, testId }: { status: JobStatus; testId: string }) {
  const labels = useJobLabels();
  const { variant, className } = VARIANTS[status];
  return (
    <Badge variant={variant} className={cn("font-normal", className)} data-status={status} data-testid={testId}>
      {labels.status(status)}
    </Badge>
  );
}
