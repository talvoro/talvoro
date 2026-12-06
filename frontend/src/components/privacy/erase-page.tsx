import { useCallback, useEffect, useState } from "react";

import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Link, useNavigate, useParams } from "@tanstack/react-router";

import { CircleAlert, Mail, Trash2 } from "lucide-react";
import { useTranslation } from "react-i18next";

import { AuthNotice } from "@/components/auth/auth-card";
import {
  AlertDialog,
  AlertDialogCancel,
  AlertDialogContent,
  AlertDialogDescription,
  AlertDialogFooter,
  AlertDialogHeader,
  AlertDialogTitle,
  AlertDialogTrigger,
} from "@/components/ui/alert-dialog";
import { Button } from "@/components/ui/button";
import {
  type ErasureReceipt,
  eraseShownCandidate,
  fetchPortalMe,
  forgetPortalCandidate,
  isErasureRefused,
  isRecentSignInRequired,
  isSamePortalCandidate,
  isSignedOutOfPortal,
  PORTAL_ME_QUERY_KEY,
  type PortalMe,
  portalRequestQuery,
  requestPortalLink,
} from "@/lib/portal";

import { MONO_CLASSES, USER_CONTENT, useFormatDate, useFormatDateTime } from "./portal-format";
import { PortalMeGate } from "./portal-me-gate";
import { PortalBackLink, PortalPageHeader, PortalRow, PortalSection } from "./portal-section";
import { usePortalSessionEnded } from "./use-portal-session-ended";

/** What erasure removes and what it keeps (spec §5.8), in the order the page lists them. */
const REMOVED = ["record", "messages", "evaluations", "files", "sessions"] as const;
const KEPT = ["counts", "consents", "requests", "audit"] as const;

/** A completed erasure: the receipt the API answered with, and who held the data. */
type Erased = { receipt: ErasureReceipt; organizationName: string };

/**
 * `/privacy/{organization_slug}/erase` (spec §7.6, §9 S8 AC 2): what erasure removes and keeps, a
 * confirmation step before anything happens, a new link when the portal session is older than 15
 * minutes, and then the receipt, or the scheduled date under a legal hold.
 *
 * A completed erasure ends the portal session on the server, so the page keeps the receipt from
 * the API's answer and forgets everything else the portal loaded.
 *
 * The erasure request names no candidate: it erases whoever the portal cookie, shared by every tab,
 * signs in. So the page checks that the candidate signed in is still the one it shows, right
 * before it sends the erasure and whenever the tab regains focus with the confirmation open; for
 * another candidate it sends nothing and shows that candidate's overview instead.
 */
export function ErasePage() {
  const { organizationSlug } = useParams({ from: "/privacy/$organizationSlug/erase" });
  const { t } = useTranslation();
  const [erased, setErased] = useState<Erased | null>(null);

  if (erased) {
    return <ErasureReceiptView organizationSlug={organizationSlug} erased={erased} />;
  }
  return (
    <PortalMeGate organizationSlug={organizationSlug} testId="page-privacy-erase" title={t("privacy.erase.title")}>
      {(me) => <EraseView organizationSlug={organizationSlug} me={me} onErased={setErased} />}
    </PortalMeGate>
  );
}

function EraseView({
  organizationSlug,
  me,
  onErased,
}: {
  organizationSlug: string;
  me: PortalMe;
  onErased: (erased: Erased) => void;
}) {
  const { t } = useTranslation();
  const queryClient = useQueryClient();
  const navigate = useNavigate();
  const sessionEnded = usePortalSessionEnded(organizationSlug);
  const formatDate = useFormatDate();
  const [confirming, setConfirming] = useState(false);
  const [scheduled, setScheduled] = useState<ErasureReceipt | null>(null);
  const holdUntil = me.profile.legal_hold_until ?? null;
  const underHold = holdUntil !== null && new Date(holdUntil).getTime() > Date.now();
  // Another candidate signed in to this browser: forget the earlier one's data, and show the
  // overview of the candidate signed in now, with the reason.
  const candidateChanged = useCallback(
    (current: PortalMe) => {
      setConfirming(false);
      forgetPortalCandidate(queryClient);
      queryClient.setQueryData<PortalMe>(PORTAL_ME_QUERY_KEY, current);
      void navigate({
        to: "/privacy/$organizationSlug",
        params: { organizationSlug },
        search: { notice: "candidate-changed" },
        replace: true,
      });
    },
    [queryClient, navigate, organizationSlug],
  );
  useEffect(() => {
    if (!confirming) {
      return;
    }
    const controller = new AbortController();
    const check = () => {
      if (document.visibilityState !== "visible") {
        return;
      }
      fetchPortalMe(controller.signal).then(
        (current) => {
          if (!controller.signal.aborted && !isSamePortalCandidate(me, current)) {
            candidateChanged(current);
          }
        },
        (error: unknown) => {
          // Any other failure is left to the check that runs again before the erasure is sent.
          if (!controller.signal.aborted) {
            sessionEnded(error);
          }
        },
      );
    };
    window.addEventListener("focus", check);
    document.addEventListener("visibilitychange", check);
    return () => {
      controller.abort();
      window.removeEventListener("focus", check);
      document.removeEventListener("visibilitychange", check);
    };
  }, [confirming, me, candidateChanged, sessionEnded]);
  const erase = useMutation({
    mutationFn: () => eraseShownCandidate(me),
    onSuccess: (outcome) => {
      if (outcome.kind === "candidate-changed") {
        candidateChanged(outcome.me);
        return;
      }
      const { receipt } = outcome;
      setConfirming(false);
      if (receipt.status === "completed") {
        onErased({ receipt, organizationName: me.controller.organization_name });
        // The session is gone on the server, and so is the data: nothing of it stays in memory.
        queryClient.removeQueries({ queryKey: ["portal"] });
        return;
      }
      setScheduled(receipt);
      // Every consent was withdrawn and the request is listed: the overview loads again.
      void queryClient.invalidateQueries({ queryKey: PORTAL_ME_QUERY_KEY });
    },
    onError: (error) => {
      if (sessionEnded(error) || isRecentSignInRequired(error)) {
        setConfirming(false);
      }
    },
  });
  const newLink = useMutation({
    mutationFn: () => requestPortalLink({ organization_slug: organizationSlug, email: me.candidate.email }),
  });

  const pending = me.requests.find((request) => request.kind === "erasure" && request.status === "scheduled");
  if (scheduled || pending) {
    return (
      <ErasureScheduledView
        organizationSlug={organizationSlug}
        requestId={scheduled?.request_id ?? pending?.id ?? ""}
        executeAfter={scheduled?.execute_after ?? null}
      />
    );
  }

  const recentSignIn = erase.isError && isRecentSignInRequired(erase.error);
  const failed = erase.isError && !recentSignIn && !isSignedOutOfPortal(erase.error);
  // "Nothing was erased" only after a definitive refusal; a lost answer leaves the result unknown.
  const failure = failed ? (isErasureRefused(erase.error) ? "refused" : "unconfirmed") : null;

  return (
    <section
      data-testid="privacy-erase"
      data-hold={underHold ? "legal-hold" : "none"}
      aria-labelledby="privacy-erase-title"
      className="flex w-full max-w-3xl flex-col gap-6"
    >
      <PortalBackLink organizationSlug={organizationSlug} testId="privacy-erase-back" />
      <PortalPageHeader
        id="privacy-erase-title"
        title={t("privacy.erase.title")}
        description={t("privacy.erase.description")}
      />

      <div className="grid gap-4 sm:grid-cols-2">
        <PortalSection id="privacy-erase-removed" title={t("privacy.erase.removedTitle")}>
          <ul className="bg-card text-card-foreground flex list-disc flex-col gap-2 rounded-md border py-4 pr-4 pl-9 text-sm">
            {REMOVED.map((item) => (
              <li key={item} data-testid={`privacy-erase-removed-${item}`}>
                {t(`privacy.erase.removed.${item}`)}
              </li>
            ))}
          </ul>
        </PortalSection>
        <PortalSection id="privacy-erase-kept" title={t("privacy.erase.keptTitle")}>
          <ul className="bg-card text-card-foreground flex list-disc flex-col gap-2 rounded-md border py-4 pr-4 pl-9 text-sm">
            {KEPT.map((item) => (
              <li key={item} data-testid={`privacy-erase-kept-${item}`}>
                {t(`privacy.erase.kept.${item}`)}
              </li>
            ))}
          </ul>
        </PortalSection>
      </div>

      {underHold && holdUntil ? (
        <AuthNotice testId="privacy-erase-hold">
          <p className="font-medium">{t("privacy.erase.holdTitle")}</p>
          <p>{t("privacy.erase.holdDescription")}</p>
          <p>
            <span className="text-muted-foreground">{t("privacy.erase.holdUntil")}</span>{" "}
            <span className={MONO_CLASSES} data-testid="privacy-erase-hold-until" {...USER_CONTENT}>
              {formatDate(holdUntil)}
            </span>
          </p>
        </AuthNotice>
      ) : null}
      <p className="text-muted-foreground text-sm" data-testid="privacy-erase-recent-sign-in-rule">
        {t("privacy.erase.recentSignInRule")}
      </p>

      <div role="alert" aria-live="assertive">
        {recentSignIn ? (
          <AuthNotice testId="privacy-erase-recent-sign-in">
            <p className="font-medium">{t("privacy.erase.recentSignInTitle")}</p>
            <p>{t("privacy.erase.recentSignInDescription")}</p>
          </AuthNotice>
        ) : null}
        {failure === "refused" ? (
          <AuthNotice testId="privacy-erase-error" tone="error">
            <p>{t("privacy.erase.failed")}</p>
          </AuthNotice>
        ) : null}
        {failure === "unconfirmed" ? (
          <AuthNotice testId="privacy-erase-unconfirmed" tone="error">
            <p className="font-medium">{t("privacy.erase.unconfirmedTitle")}</p>
            <p>{t("privacy.erase.unconfirmedDescription")}</p>
            <p>
              <Link
                to="/privacy/$organizationSlug"
                params={{ organizationSlug }}
                data-testid="privacy-erase-unconfirmed-check"
                // The cached overview predates the erasure: the home page reads it again.
                onClick={() => void queryClient.resetQueries({ queryKey: PORTAL_ME_QUERY_KEY })}
                className="text-foreground focus-visible:ring-ring/50 rounded-sm font-medium underline underline-offset-4 outline-hidden focus-visible:ring-[3px]"
              >
                {t("privacy.erase.unconfirmedCheck")}
              </Link>
            </p>
          </AuthNotice>
        ) : null}
      </div>
      <div role="status" aria-live="polite">
        {newLink.isSuccess ? (
          <AuthNotice testId="privacy-erase-link-sent">
            <p className="font-medium">{t("privacy.request.sentTitle")}</p>
            <p>{t("privacy.erase.linkSentDescription")}</p>
          </AuthNotice>
        ) : null}
      </div>

      <div className="flex flex-wrap justify-end gap-2">
        {recentSignIn && !newLink.isSuccess ? (
          <Button
            variant="default"
            data-testid="privacy-erase-new-link"
            disabled={newLink.isPending}
            onClick={() => newLink.mutate()}
          >
            <Mail size={16} strokeWidth={1.75} aria-hidden="true" />
            {newLink.isPending ? t("privacy.request.submitting") : t("privacy.erase.newLink")}
          </Button>
        ) : null}
        {recentSignIn ? null : (
          <AlertDialog open={confirming} onOpenChange={(open) => (erase.isPending ? undefined : setConfirming(open))}>
            <AlertDialogTrigger asChild>
              <Button variant="outline" data-testid="privacy-erase-start">
                <Trash2 size={16} strokeWidth={1.75} aria-hidden="true" />
                {t("privacy.erase.start")}
              </Button>
            </AlertDialogTrigger>
            <AlertDialogContent data-testid="privacy-erase-dialog">
              <AlertDialogHeader>
                <AlertDialogTitle>{t("privacy.erase.confirmTitle")}</AlertDialogTitle>
                <AlertDialogDescription>
                  {underHold ? t("privacy.erase.confirmScheduled") : t("privacy.erase.confirmNow")}
                </AlertDialogDescription>
              </AlertDialogHeader>
              {failure ? (
                <p
                  role="alert"
                  data-testid="privacy-erase-dialog-error"
                  data-failure={failure}
                  className="text-destructive flex items-start gap-2 text-sm font-medium"
                >
                  <CircleAlert size={16} strokeWidth={1.75} aria-hidden="true" className="mt-0.5 shrink-0" />
                  {failure === "refused" ? t("privacy.erase.failed") : t("privacy.erase.unconfirmedDialog")}
                </p>
              ) : null}
              <AlertDialogFooter>
                <AlertDialogCancel data-testid="privacy-erase-cancel" disabled={erase.isPending}>
                  {t("privacy.erase.cancel")}
                </AlertDialogCancel>
                <Button
                  variant="destructive"
                  data-testid="privacy-erase-confirm"
                  disabled={erase.isPending}
                  onClick={() => erase.mutate()}
                >
                  {erase.isPending ? t("privacy.erase.erasing") : t("privacy.erase.confirm")}
                </Button>
              </AlertDialogFooter>
            </AlertDialogContent>
          </AlertDialog>
        )}
      </div>
    </section>
  );
}

/** The receipt of a completed erasure, from the API's answer: the session and the data are gone. */
function ErasureReceiptView({ organizationSlug, erased }: { organizationSlug: string; erased: Erased }) {
  const { t } = useTranslation();
  const formatDateTime = useFormatDateTime();
  const { receipt, organizationName } = erased;
  return (
    <section
      data-testid="privacy-erasure-receipt"
      data-status={receipt.status}
      aria-labelledby="privacy-erasure-receipt-title"
      className="flex w-full max-w-3xl flex-col gap-6"
    >
      <PortalPageHeader
        id="privacy-erasure-receipt-title"
        title={t("privacy.erase.receiptTitle")}
        description={t("privacy.erase.receiptDescription")}
      />
      <dl className="bg-card text-card-foreground rounded-md border px-5 py-2">
        <PortalRow label={t("privacy.home.organization")} testId="privacy-erasure-receipt-organization">
          <span {...USER_CONTENT}>{organizationName}</span>
        </PortalRow>
        {receipt.erased_at ? (
          <PortalRow label={t("privacy.erase.erasedAt")} testId="privacy-erasure-receipt-erased-at">
            <span className={MONO_CLASSES} {...USER_CONTENT}>
              {formatDateTime(receipt.erased_at)}
            </span>
          </PortalRow>
        ) : null}
        <PortalRow label={t("privacy.receipt.receiptId")} testId="privacy-erasure-receipt-id">
          <span className={`${MONO_CLASSES} break-all`} {...USER_CONTENT}>
            {receipt.request_id}
          </span>
        </PortalRow>
      </dl>
      <p className="text-muted-foreground text-sm" data-testid="privacy-erasure-receipt-signed-out">
        {t("privacy.erase.receiptSignedOut")}
      </p>
      <PortalBackLink organizationSlug={organizationSlug} testId="privacy-erasure-receipt-back" />
    </section>
  );
}

/**
 * An erasure that waits for the end of a legal hold. The date comes from the erasure's answer, or
 * from the request when the candidate comes back to the page later.
 */
function ErasureScheduledView({
  organizationSlug,
  requestId,
  executeAfter,
}: {
  organizationSlug: string;
  requestId: string;
  executeAfter: string | null;
}) {
  const { t } = useTranslation();
  const formatDate = useFormatDate();
  const request = useQuery({ ...portalRequestQuery(requestId), enabled: executeAfter === null });
  const read = request.data?.access === "granted" ? request.data.value : null;
  const date = executeAfter ?? read?.execute_after ?? null;

  return (
    <section
      data-testid="privacy-erasure-scheduled"
      aria-labelledby="privacy-erasure-scheduled-title"
      className="flex w-full max-w-3xl flex-col gap-6"
    >
      <PortalBackLink organizationSlug={organizationSlug} testId="privacy-erase-back" />
      <PortalPageHeader
        id="privacy-erasure-scheduled-title"
        title={t("privacy.erase.scheduledTitle")}
        description={t("privacy.erase.scheduledDescription")}
      />
      <dl className="bg-card text-card-foreground rounded-md border px-5 py-2">
        <PortalRow label={t("privacy.erase.scheduledFor")} testId="privacy-erasure-scheduled-date">
          {date ? (
            <span className={MONO_CLASSES} {...USER_CONTENT}>
              {formatDate(date)}
            </span>
          ) : (
            <span className="text-muted-foreground" data-testid="privacy-erasure-scheduled-date-missing">
              {request.isError || request.data?.access === "denied"
                ? t("privacy.requestPage.loadFailed")
                : t("privacy.requestPage.loading")}
            </span>
          )}
        </PortalRow>
        <PortalRow label={t("privacy.receipt.receiptId")} testId="privacy-erasure-scheduled-id">
          <span className={`${MONO_CLASSES} break-all`} {...USER_CONTENT}>
            {requestId}
          </span>
        </PortalRow>
      </dl>
    </section>
  );
}
