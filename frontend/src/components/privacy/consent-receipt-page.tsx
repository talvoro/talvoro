import { useQuery } from "@tanstack/react-query";
import { useParams } from "@tanstack/react-router";

import { useTranslation } from "react-i18next";

import { AuthCard, AuthNotice } from "@/components/auth/auth-card";
import { QueryError, QueryLoading } from "@/components/shell/query-status";
import { isApiError } from "@/lib/api-client";
import { type ConsentReceipt, fetchConsentReceipt, isSignedOutOfPortal, portalReceiptQueryKey } from "@/lib/portal";

import { NoticeText } from "./notice-text";
import { MONO_CLASSES, USER_CONTENT, useFormatDateTime } from "./portal-format";
import { PortalRequestCard } from "./portal-request-card";
import { PortalBackLink, PortalRow } from "./portal-section";

/**
 * `/privacy/{organization_slug}/receipts/{consent_id}` (spec §7.4, §9 S4 AC 2): one ledger row of
 * the candidate with everything they need to prove what they agreed to, including the notice as
 * it was shown and its hash.
 */
export function ConsentReceiptPage() {
  const { organizationSlug, consentId } = useParams({ from: "/privacy/$organizationSlug/receipts/$consentId" });
  const { t } = useTranslation();
  const receipt = useQuery({
    queryKey: portalReceiptQueryKey(consentId),
    queryFn: ({ signal }) => fetchConsentReceipt(consentId, signal),
    // A receipt never changes.
    staleTime: Number.POSITIVE_INFINITY,
    refetchOnWindowFocus: false,
  });

  if (receipt.data) {
    return <ReceiptView organizationSlug={organizationSlug} receipt={receipt.data} />;
  }
  if (receipt.isError && isSignedOutOfPortal(receipt.error)) {
    return <PortalRequestCard organizationSlug={organizationSlug} />;
  }
  if (receipt.isError && isApiError(receipt.error) && receipt.error.status === 404) {
    return (
      <AuthCard
        testId="page-privacy-receipt-not-found"
        title={t("privacy.receipt.notFoundTitle")}
        description={t("privacy.receipt.notFoundDescription")}
      >
        <div role="alert" aria-live="assertive">
          <AuthNotice testId="consent-receipt-not-found" tone="error">
            <p>{t("privacy.receipt.notFound")}</p>
          </AuthNotice>
        </div>
        <PortalBackLink organizationSlug={organizationSlug} testId="consent-receipt-back" />
      </AuthCard>
    );
  }
  if (receipt.isError) {
    return (
      <AuthCard
        testId="page-privacy-receipt"
        title={t("privacy.receipt.title")}
        description={t("privacy.receipt.loadFailed")}
      >
        <QueryError
          error={receipt.error}
          testId="consent-receipt-error"
          message={t("privacy.receipt.loadFailed")}
          retryLabel={t("privacy.home.retry")}
          onRetry={() => void receipt.refetch()}
        />
        <PortalBackLink organizationSlug={organizationSlug} testId="consent-receipt-back" />
      </AuthCard>
    );
  }
  return (
    <AuthCard
      testId="page-privacy-receipt"
      title={t("privacy.receipt.title")}
      description={t("privacy.receipt.loading")}
    >
      <QueryLoading testId="consent-receipt-loading" label={t("privacy.receipt.loading")} />
    </AuthCard>
  );
}

function ReceiptView({ organizationSlug, receipt }: { organizationSlug: string; receipt: ConsentReceipt }) {
  const { t } = useTranslation();
  const formatDateTime = useFormatDateTime();
  const purpose = t(`privacy.purposes.${receipt.purpose}.title`);
  const { notice } = receipt;

  return (
    <section
      data-testid="consent-receipt"
      data-action={receipt.action}
      data-purpose={receipt.purpose}
      aria-labelledby="consent-receipt-title"
      className="flex w-full max-w-3xl flex-col gap-6"
    >
      <PortalBackLink organizationSlug={organizationSlug} testId="consent-receipt-back" />
      <header className="flex flex-col gap-1.5">
        <h1 id="consent-receipt-title" className="font-display text-2xl font-semibold tracking-tight">
          {t("privacy.receipt.title")}
        </h1>
        <p className="text-muted-foreground text-sm">{t("privacy.receipt.description")}</p>
      </header>
      <dl className="bg-card text-card-foreground rounded-md border px-5 py-2">
        <PortalRow label={t("privacy.receipt.purpose")} testId="consent-receipt-purpose">
          {purpose}
        </PortalRow>
        <PortalRow label={t("privacy.receipt.action")} testId="consent-receipt-action">
          {t(`privacy.receipt.actions.${receipt.action}`)}
        </PortalRow>
        <PortalRow label={t("privacy.receipt.occurredAt")} testId="consent-receipt-occurred-at">
          <span className={MONO_CLASSES} {...USER_CONTENT}>
            {formatDateTime(receipt.occurred_at)}
          </span>
        </PortalRow>
        {receipt.expires_at ? (
          <PortalRow label={t("privacy.receipt.expiresAt")} testId="consent-receipt-expires-at">
            <span className={MONO_CLASSES} {...USER_CONTENT}>
              {formatDateTime(receipt.expires_at)}
            </span>
          </PortalRow>
        ) : null}
        <PortalRow label={t("privacy.home.organization")} testId="consent-receipt-organization">
          <span {...USER_CONTENT}>{receipt.organization_name}</span>
        </PortalRow>
        <PortalRow label={t("privacy.home.businessUnit")} testId="consent-receipt-business-unit">
          <span {...USER_CONTENT}>{receipt.business_unit_name}</span>
        </PortalRow>
        <PortalRow label={t("privacy.receipt.noticeVersion")} testId="consent-receipt-notice-version">
          <span className={MONO_CLASSES} {...USER_CONTENT}>
            {t("privacy.receipt.noticeVersionValue", {
              pack: notice.pack,
              version: notice.version,
              locale: notice.locale,
            })}
          </span>
        </PortalRow>
        <PortalRow label={t("privacy.receipt.noticeHash")} testId="consent-receipt-notice-hash">
          <span className={`${MONO_CLASSES} break-all`} {...USER_CONTENT}>
            {notice.sha256}
          </span>
        </PortalRow>
        <PortalRow label={t("privacy.receipt.receiptId")} testId="consent-receipt-id">
          <span className={`${MONO_CLASSES} break-all`} {...USER_CONTENT}>
            {receipt.consent_id}
          </span>
        </PortalRow>
      </dl>
      <section aria-labelledby="consent-receipt-notice-title" className="flex flex-col gap-3">
        <h2 id="consent-receipt-notice-title" className="font-display text-lg font-semibold tracking-tight">
          {t("privacy.receipt.noticeTitle")}
        </h2>
        {notice.text ? (
          <NoticeText
            text={notice.text}
            lang={notice.locale}
            testId="consent-receipt-notice-text"
            label={t("privacy.receipt.noticeTitle")}
          />
        ) : (
          <p className="text-muted-foreground text-sm" data-testid="consent-receipt-notice-missing">
            {t("privacy.receipt.noticeMissing")}
          </p>
        )}
      </section>
    </section>
  );
}
