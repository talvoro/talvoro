import { useState } from "react";

import { useMutation, useQueryClient } from "@tanstack/react-query";
import { Link, useNavigate, useParams, useSearch } from "@tanstack/react-router";

import { zodResolver } from "@hookform/resolvers/zod";
import type { ParseKeys } from "i18next";
import { CircleAlert } from "lucide-react";
import { Controller, useForm, useWatch } from "react-hook-form";
import { useTranslation } from "react-i18next";
import { z } from "zod";

import { AuthCard } from "@/components/auth/auth-card";
import { useRequestLabels } from "@/components/candidates/candidate-labels";
import { FieldShell } from "@/components/forms/field-shell";
import { Button } from "@/components/ui/button";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import { Textarea } from "@/components/ui/textarea";
import { isApiError } from "@/lib/api-client";
import {
  getPortalSessionEpoch,
  isSessionForAddress,
  PORTAL_ME_QUERY_KEY,
  type PortalMe,
  REVIEW_KINDS,
  REVIEW_MESSAGE_MAX,
  type ReviewKind,
  ReviewSubmissionUnconfirmedError,
  requestReviewForShownCandidate,
} from "@/lib/portal";
import { serverFieldErrors } from "@/lib/server-errors";

import { MONO_CLASSES, USER_CONTENT, useFormatDateTime } from "./portal-format";
import { PortalMeGate } from "./portal-me-gate";
import { PortalRequestCard } from "./portal-request-card";
import { PortalBackLink, PortalPageHeader } from "./portal-section";
import { usePortalSessionEnded } from "./use-portal-session-ended";
import { usePortalSessionEpoch } from "./use-portal-session-epoch";

/** The evaluation select's value for a request about no evaluation in particular. */
const NO_EVALUATION = "none";

const reviewSchema = z.object({
  kind: z.enum(REVIEW_KINDS),
  evaluation: z.string(),
  message: z
    .string()
    .refine((value) => value.trim().length >= 1, {
      error: "privacy.review.validation.messageRequired" satisfies ParseKeys,
    })
    .refine((value) => [...value].length <= REVIEW_MESSAGE_MAX, {
      error: "privacy.review.validation.messageTooLong" satisfies ParseKeys,
    }),
});
type ReviewValues = z.infer<typeof reviewSchema>;

/** The form's search: the kind and evaluation to start from, as the evaluation list links them. */
export type ReviewRequestSearch = { kind?: ReviewKind; evaluation?: string };

/**
 * `/privacy/{organization_slug}/requests/new` (spec §7.5, §9 S8 AC 1): a human review of an AI
 * evaluation, or a dispute of the data. The request changes nothing by itself: a person at the
 * organization reads it and answers, and the answer is read on the request's page.
 */
export function ReviewRequestPage() {
  const { organizationSlug } = useParams({ from: "/privacy/$organizationSlug/requests/new" });
  const { t } = useTranslation();
  const epoch = usePortalSessionEpoch();
  const [openingEpoch] = useState(epoch);
  const [sessionChanged, setSessionChanged] = useState(false);
  if (sessionChanged || epoch !== openingEpoch) {
    return (
      <AuthCard
        testId="privacy-review-session-changed"
        title={t("privacy.review.title")}
        description={t("privacy.review.sessionChanged")}
      >
        <PortalBackLink organizationSlug={organizationSlug} testId="privacy-review-back" />
        <Button
          type="button"
          variant="secondary"
          disabled
          className="bg-muted text-muted-foreground disabled:opacity-100"
          data-testid="privacy-review-submit"
        >
          {t("privacy.review.submit")}
        </Button>
      </AuthCard>
    );
  }
  return (
    <PortalMeGate organizationSlug={organizationSlug} testId="page-privacy-review" title={t("privacy.review.title")}>
      {(me) =>
        isSessionForAddress(me, organizationSlug) ? (
          <ReviewRequestForm
            organizationSlug={organizationSlug}
            me={me}
            openingEpoch={openingEpoch}
            onSessionChanged={() => setSessionChanged(true)}
          />
        ) : (
          <PortalRequestCard organizationSlug={organizationSlug} reason="organization-mismatch" />
        )
      }
    </PortalMeGate>
  );
}

function ReviewRequestForm({
  organizationSlug,
  me,
  openingEpoch,
  onSessionChanged,
}: {
  organizationSlug: string;
  me: PortalMe;
  openingEpoch: string;
  onSessionChanged: () => void;
}) {
  const { t, i18n } = useTranslation();
  const search = useSearch({ from: "/privacy/$organizationSlug/requests/new" });
  const labels = useRequestLabels();
  const formatDateTime = useFormatDateTime();
  const queryClient = useQueryClient();
  const navigate = useNavigate();
  const sessionEnded = usePortalSessionEnded(organizationSlug);
  const evaluations = me.ai_evaluations;
  const startEvaluation = evaluations.some((evaluation) => evaluation.id === search.evaluation)
    ? (search.evaluation ?? NO_EVALUATION)
    : NO_EVALUATION;
  const form = useForm<ReviewValues>({
    resolver: zodResolver(reviewSchema),
    defaultValues: { kind: search.kind ?? "human_review", evaluation: startEvaluation, message: "" },
  });
  const kind = useWatch({ control: form.control, name: "kind" });
  const mutation = useMutation({
    mutationFn: (values: ReviewValues) =>
      requestReviewForShownCandidate(queryClient, me, organizationSlug, openingEpoch, {
        kind: values.kind,
        message: values.message,
        ai_audit_entry_id:
          values.kind === "human_review" && values.evaluation !== NO_EVALUATION ? values.evaluation : null,
      }),
    onSuccess: (request) => {
      if (!request || getPortalSessionEpoch(queryClient) !== openingEpoch) {
        onSessionChanged();
        return;
      }
      void queryClient.invalidateQueries({ queryKey: PORTAL_ME_QUERY_KEY });
      void navigate({
        to: "/privacy/$organizationSlug/requests/$requestId",
        params: { organizationSlug, requestId: request.id },
        search: { sent: true },
      });
    },
    onError: (error) => {
      if (getPortalSessionEpoch(queryClient) !== openingEpoch) {
        onSessionChanged();
        return;
      }
      if (sessionEnded(error)) {
        return;
      }
      if (error instanceof ReviewSubmissionUnconfirmedError) {
        void queryClient.invalidateQueries({ queryKey: PORTAL_ME_QUERY_KEY, refetchType: "none" });
        return;
      }
      if (isApiError(error) && serverFieldErrors(error, ["message"] as const).length > 0) {
        form.setError("message", { type: "server", message: "privacy.review.validation.messageRequired" });
        form.setFocus("message");
      }
    },
  });
  const { errors } = form.formState;
  const unconfirmed = mutation.error instanceof ReviewSubmissionUnconfirmedError;
  const showGeneralError =
    mutation.isError && !(isApiError(mutation.error) && mutation.error.status === 401) && !errors.message;

  return (
    <section
      data-testid="privacy-review"
      aria-labelledby="privacy-review-title"
      className="flex w-full max-w-3xl flex-col gap-6"
    >
      <PortalBackLink organizationSlug={organizationSlug} testId="privacy-review-back" />
      <PortalPageHeader
        id="privacy-review-title"
        title={t("privacy.review.title")}
        description={t("privacy.review.description")}
      />
      <form
        noValidate
        onSubmit={form.handleSubmit((values) => mutation.mutate(values))}
        data-testid="privacy-review-form"
        className="bg-card text-card-foreground flex flex-col gap-5 rounded-md border p-5"
      >
        <FieldShell
          testId="review-kind"
          label={t("privacy.review.kindLabel")}
          hint={t(`privacy.review.kindHints.${kind}`)}
        >
          {(control) => (
            <Controller
              control={form.control}
              name="kind"
              render={({ field }) => (
                <Select value={field.value} onValueChange={field.onChange}>
                  <SelectTrigger {...control} ref={field.ref} className="w-full" data-testid="field-review-kind">
                    <SelectValue />
                  </SelectTrigger>
                  <SelectContent position="popper">
                    {REVIEW_KINDS.map((option) => (
                      <SelectItem key={option} value={option} data-testid={`review-kind-option-${option}`}>
                        {labels.kind(option)}
                      </SelectItem>
                    ))}
                  </SelectContent>
                </Select>
              )}
            />
          )}
        </FieldShell>
        {kind === "human_review" && evaluations.length > 0 ? (
          <FieldShell
            testId="review-evaluation"
            label={t("privacy.review.evaluationLabel")}
            hint={t("privacy.review.evaluationHint")}
          >
            {(control) => (
              <Controller
                control={form.control}
                name="evaluation"
                render={({ field }) => (
                  <Select value={field.value} onValueChange={field.onChange}>
                    <SelectTrigger
                      {...control}
                      ref={field.ref}
                      className="w-full"
                      data-testid="field-review-evaluation"
                    >
                      <SelectValue />
                    </SelectTrigger>
                    <SelectContent position="popper">
                      <SelectItem value={NO_EVALUATION} data-testid="review-evaluation-option-none">
                        {t("privacy.review.anyEvaluation")}
                      </SelectItem>
                      {evaluations.map((evaluation) => (
                        <SelectItem
                          key={evaluation.id}
                          value={evaluation.id}
                          data-testid={`review-evaluation-option-${evaluation.id}`}
                        >
                          {t(`privacy.purposes.${evaluation.purpose}.title`)}{" "}
                          <span className={MONO_CLASSES} {...USER_CONTENT}>
                            {formatDateTime(evaluation.occurred_at)}
                          </span>
                        </SelectItem>
                      ))}
                    </SelectContent>
                  </Select>
                )}
              />
            )}
          </FieldShell>
        ) : null}
        {kind === "human_review" && evaluations.length === 0 ? (
          <p className="text-muted-foreground text-sm" data-testid="privacy-review-no-evaluations">
            {t("privacy.review.noEvaluations")}
          </p>
        ) : null}
        <FieldShell
          testId="review-message"
          label={t("privacy.review.messageLabel")}
          hint={t("privacy.review.messageHint", {
            max: new Intl.NumberFormat(i18n.language).format(REVIEW_MESSAGE_MAX),
          })}
          error={errors.message?.message ? t(errors.message.message as ParseKeys) : undefined}
        >
          {(control) => (
            <Textarea {...control} rows={6} data-testid="field-review-message" {...form.register("message")} />
          )}
        </FieldShell>
        <div role="alert" aria-live="assertive">
          {unconfirmed || showGeneralError ? (
            <p
              data-testid="privacy-review-error"
              className="text-destructive flex items-start gap-2 text-sm font-medium"
            >
              <CircleAlert size={16} strokeWidth={1.75} aria-hidden="true" className="mt-0.5 shrink-0" />
              {unconfirmed ? t("privacy.review.unconfirmed") : t("privacy.review.failed")}
            </p>
          ) : null}
        </div>
        {unconfirmed ? (
          <Link
            to="/privacy/$organizationSlug"
            params={{ organizationSlug }}
            data-testid="privacy-review-unconfirmed-check"
            onClick={() => void queryClient.resetQueries({ queryKey: PORTAL_ME_QUERY_KEY })}
            className="text-foreground focus-visible:ring-ring/50 w-fit rounded-sm text-sm font-medium underline underline-offset-4 outline-hidden focus-visible:ring-[3px]"
          >
            {t("privacy.receipt.back")}
          </Link>
        ) : null}
        <div className="flex justify-end">
          <Button type="submit" disabled={mutation.isPending} data-testid="privacy-review-submit">
            {mutation.isPending ? t("privacy.review.submitting") : t("privacy.review.submit")}
          </Button>
        </div>
      </form>
    </section>
  );
}
