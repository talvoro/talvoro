/**
 * The candidate privacy portal's API calls (consent, privacy, and AI audit spec §7.3, §7.4, §9 S4).
 *
 * - The portal session is the `__Host-talvoro_portal` cookie, separate from the staff session. The
 *   portal uses a client of its own, which does not report errors to the staff session watcher
 *   (`watchSessionExpiry`): a portal `401` never ends a staff session open in the same browser.
 * - The magic link's token travels only in a request body (`link-token.ts`).
 * - `POST /v1/portal/links` answers the same `202` whatever the account (decision B1), so the page
 *   shows the same confirmation whatever happens and this call never rejects.
 */
import type { QueryClient } from "@tanstack/react-query";

import { type ApiClient, type ApiError, createApiClient, isApiError } from "./api-client";
import type { components } from "./api-types.gen";

export type PortalMe = components["schemas"]["PortalMe"];
export type PortalNotice = components["schemas"]["NoticeBody"];
export type ConsentPurpose = components["schemas"]["PurposeBody"];
export type PortalConsentState = components["schemas"]["PortalConsentState"];
export type ConsentStatus = components["schemas"]["ConsentStatusBody"];
export type ConsentDecisionAction = components["schemas"]["ConsentDecisionAction"];
export type ConsentDecisionResult = components["schemas"]["ConsentDecisionResult"];
export type ConsentReceipt = components["schemas"]["ConsentReceipt"];
export type PortalAiEvaluation = components["schemas"]["PortalAiEvaluation"];
export type PortalPrivacyRequest = components["schemas"]["PortalPrivacyRequest"];
export type PortalRequestDetail = components["schemas"]["PortalRequestDetail"];
export type PortalRequestEntry = components["schemas"]["RequestEntry"];
export type ReviewKind = components["schemas"]["ReviewKind"];
export type CreateReviewRequest = components["schemas"]["CreateReviewRequest"];
export type ErasureReceipt = components["schemas"]["ErasureBody"];
export type CandidateExport = components["schemas"]["CandidateExport"];

/** The kinds of review request a candidate files in the portal (spec §7.5), in the order the form offers them. */
export const REVIEW_KINDS = ["human_review", "dispute"] as const satisfies readonly ReviewKind[];

/** A review request's message: 1 to 2,000 characters (spec §5.6). */
export const REVIEW_MESSAGE_MAX = 2000;

/** The file name of the downloaded export, as the API's `Content-Disposition` names it. */
export const EXPORT_FILE_NAME = "talvoro-candidate-export.json";

/** The consent purposes, in the order the portal shows them (spec §6.1). */
export const CONSENT_PURPOSES = [
  "ai_scoring",
  "interview_recording",
  "talent_pool",
] as const satisfies readonly ConsentPurpose[];

/** A magic link that is unknown, expired, or already used: one type for all three (spec §4). */
export const INVALID_TOKEN_TYPE = "urn:talvoro:problem:invalid-token";
/** A sign-in for a candidate whose data was erased (spec §4). */
export const CANDIDATE_ANONYMIZED_TYPE = "urn:talvoro:problem:candidate-anonymized";
/** A grant that names a notice version or hash that is no longer current (spec §4). */
export const NOTICE_CHANGED_TYPE = "urn:talvoro:problem:notice-changed";
/** A grant while the candidate's erasure waits for the end of a legal hold (spec §4, §7.6). */
export const ERASURE_SCHEDULED_TYPE = "urn:talvoro:problem:erasure-scheduled";

/** An erasure in a portal session opened more than 15 minutes ago (spec §7.6). */
export const RECENT_SIGN_IN_REQUIRED_TYPE = "urn:talvoro:problem:recent-sign-in-required";

/** The portal's own client: same API base as the app, no staff session watcher. */
export const portalClient = createApiClient({ baseUrl: import.meta.env.VITE_API_BASE_URL });

/** The signed-in candidate's overview. Its key is the same for every organization slug. */
export const PORTAL_ME_QUERY_KEY = ["portal", "me"] as const;

export function portalReceiptQueryKey(consentId: string) {
  return ["portal", "receipt", consentId] as const;
}

/** Whether the API refused the link itself (unknown, expired, used, or an erased candidate). */
export function isInvalidPortalLink(error: unknown): error is ApiError {
  return isApiError(error) && (error.type === INVALID_TOKEN_TYPE || error.type === CANDIDATE_ANONYMIZED_TYPE);
}

export function portalRequestQueryKey(requestId: string) {
  return ["portal", "request", requestId] as const;
}

/** Whether the browser holds no portal session, or one that ended. */
export function isSignedOutOfPortal(error: unknown): error is ApiError {
  return isApiError(error) && error.status === 401;
}

/** Whether a grant named a notice that changed since the page loaded it. */
export function isNoticeChanged(error: unknown): error is ApiError {
  return isApiError(error) && error.type === NOTICE_CHANGED_TYPE;
}

/** Whether the API refused a grant because the candidate's erasure is scheduled. */
export function isErasureScheduled(error: unknown): error is ApiError {
  return isApiError(error) && error.type === ERASURE_SCHEDULED_TYPE;
}

/** Whether the API refused an erasure because the portal session is older than 15 minutes. */
export function isRecentSignInRequired(error: unknown): error is ApiError {
  return isApiError(error) && error.type === RECENT_SIGN_IN_REQUIRED_TYPE;
}

/** `POST /v1/portal/links`. Never rejects: see the module comment. */
export async function requestPortalLink(
  body: { organization_slug: string; email: string },
  client: ApiClient = portalClient,
): Promise<void> {
  try {
    await client.POST("/v1/portal/links", { body });
  } catch {
    // Deliberately ignored: the page shows the same confirmation in every case.
  }
}

/** `POST /v1/portal/sessions`: redeems the link and keeps the overview it answers with. */
export async function openPortalSession(
  queryClient: QueryClient,
  token: string,
  client: ApiClient = portalClient,
): Promise<PortalMe> {
  const me = await client.POST("/v1/portal/sessions", { body: { token } });
  queryClient.setQueryData<PortalMe>(PORTAL_ME_QUERY_KEY, me);
  return me;
}

/** `GET /v1/portal/me`. A `401` means there is no portal session. */
export function fetchPortalMe(signal?: AbortSignal, client: ApiClient = portalClient): Promise<PortalMe> {
  return client.GET("/v1/portal/me", signal ? { signal } : {});
}

/**
 * `PUT /v1/portal/consents/{purpose}` with the notice the candidate saw: its version and hash. A
 * withdrawal names the notice too; the API accepts any for a withdrawal.
 */
export function decideConsent(
  purpose: ConsentPurpose,
  action: ConsentDecisionAction,
  notice: Pick<PortalNotice, "version" | "sha256">,
  client: ApiClient = portalClient,
): Promise<ConsentDecisionResult> {
  return client.PUT("/v1/portal/consents/{purpose}", {
    params: { path: { purpose } },
    body: { action, notice_version: notice.version, notice_sha256: notice.sha256 },
  });
}

/** `GET /v1/portal/consents/receipts/{consent_id}`. */
export function fetchConsentReceipt(
  consentId: string,
  signal?: AbortSignal,
  client: ApiClient = portalClient,
): Promise<ConsentReceipt> {
  return client.GET("/v1/portal/consents/receipts/{consent_id}", {
    params: { path: { consent_id: consentId } },
    ...(signal ? { signal } : {}),
  });
}

/** `GET /v1/portal/export`: the candidate's own data, as one JSON document (spec §7.5). */
export function fetchPortalExport(client: ApiClient = portalClient): Promise<CandidateExport> {
  return client.GET("/v1/portal/export");
}

/** `POST /v1/portal/requests`: a human review or a dispute (spec §7.5). */
export function createReviewRequest(
  body: CreateReviewRequest,
  client: ApiClient = portalClient,
): Promise<PortalRequestEntry> {
  return client.POST("/v1/portal/requests", { body });
}

/** `GET /v1/portal/requests/{id}`: the request with its message and, once resolved, the answer. */
export function fetchPortalRequest(
  requestId: string,
  signal?: AbortSignal,
  client: ApiClient = portalClient,
): Promise<PortalRequestDetail> {
  return client.GET("/v1/portal/requests/{id}", {
    params: { path: { id: requestId } },
    ...(signal ? { signal } : {}),
  });
}

/** `POST /v1/portal/erasure` with the confirmation the candidate gave (spec §7.6). */
export function eraseMyData(client: ApiClient = portalClient): Promise<ErasureReceipt> {
  return client.POST("/v1/portal/erasure", { body: { confirm: true } });
}

/** `DELETE /v1/portal/sessions/current`, then forgets everything the portal loaded. */
export async function signOutOfPortal(queryClient: QueryClient, client: ApiClient = portalClient): Promise<void> {
  await client.DELETE("/v1/portal/sessions/current");
  endPortalSession(queryClient);
}

/**
 * Drops the portal's cached data, so nothing of the candidate stays in memory. The overview is
 * reset rather than removed: a page that shows it asks the API again, gets `401`, and shows the
 * request form.
 */
export function endPortalSession(queryClient: QueryClient): void {
  queryClient.removeQueries({ queryKey: ["portal", "receipt"] });
  queryClient.removeQueries({ queryKey: ["portal", "request"] });
  void queryClient.resetQueries({ queryKey: PORTAL_ME_QUERY_KEY });
}
