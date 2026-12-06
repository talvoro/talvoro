import { createFileRoute } from "@tanstack/react-router";

import { ReviewRequestPage, type ReviewRequestSearch } from "@/components/privacy/review-request-page";
import { REVIEW_KINDS, type ReviewKind } from "@/lib/portal";

function isReviewKind(value: unknown): value is ReviewKind {
  return REVIEW_KINDS.some((kind) => kind === value);
}

/** `kind` and `evaluation` preset the form, as the evaluation list links it; anything else is dropped. */
export const Route = createFileRoute("/privacy/$organizationSlug/requests/new")({
  validateSearch: (search: Record<string, unknown>): ReviewRequestSearch => ({
    ...(isReviewKind(search.kind) ? { kind: search.kind } : {}),
    ...(typeof search.evaluation === "string" ? { evaluation: search.evaluation } : {}),
  }),
  staticData: { page: { titleKey: "privacy.review.title" } },
  component: ReviewRequestPage,
});
