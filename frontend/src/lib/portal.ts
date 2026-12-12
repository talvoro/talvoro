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
import { type QueryClient, queryOptions } from "@tanstack/react-query";

import { type ApiClient, type ApiError, createApiClient, isApiError } from "./api-client";
import type { components } from "./api-types.gen";
import {
  announcePortalSessionChange,
  clearPortalSessionRecord,
  forgetInMemoryPortalSessionRecord,
  readPortalSessionRecord,
  readPortalSessionVersion,
  recordPortalSession,
} from "./portal-session";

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

/**
 * What a portal page read for the current session: the value, or the API's refusal. A `401` (no
 * session) or `404` (not this candidate's) is kept as the query's data, so it replaces whatever an
 * earlier session loaded under the same key: the page never shows the earlier value again.
 */
export type PortalRead<T> = { access: "granted"; value: T } | { access: "denied"; status: 401 | 404 };

async function readForSession<T>(load: () => Promise<T>): Promise<PortalRead<T>> {
  try {
    return { access: "granted", value: await load() };
  } catch (error) {
    if (isApiError(error) && (error.status === 401 || error.status === 404)) {
      return { access: "denied", status: error.status };
    }
    throw error;
  }
}

/**
 * The value a page may show: only what a fetch for the current session answered after the page
 * opened. Cached data from before (another session, or another candidate) never shows, also while
 * the page reads it again.
 */
export function currentPortalRead<T>(query: {
  status: "pending" | "error" | "success";
  isFetchedAfterMount: boolean;
  isFetching: boolean;
  data: PortalRead<T> | undefined;
}): PortalRead<T> | undefined {
  return query.status === "success" && query.isFetchedAfterMount && !query.isFetching ? query.data : undefined;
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

/**
 * `POST /v1/portal/sessions`: redeems the link and keeps the overview it answers with. The new
 * session replaces any earlier one in this browser, so what the portal loaded for it is forgotten,
 * here and in every other tab. The organization of the portal address the link opened is recorded
 * with the session (`portal-session.ts`).
 */
export async function openPortalSession(
  queryClient: QueryClient,
  token: string,
  organizationSlug: string,
  client: ApiClient = portalClient,
): Promise<PortalMe> {
  const me = await client.POST("/v1/portal/sessions", { body: { token } });
  await queryClient.cancelQueries({ queryKey: PORTAL_ME_QUERY_KEY });
  forgetPortalCandidate(queryClient);
  queryClient.setQueryData<PortalMe>(PORTAL_ME_QUERY_KEY, me);
  recordPortalSession({
    organizationSlug,
    organizationName: me.controller.organization_name,
    businessUnitName: me.controller.business_unit_name,
  });
  announcePortalSessionChange();
  return me;
}

/**
 * Whether the session belongs to the organization of the portal's address (`organizationSlug`):
 * the session was recorded for that address at sign-in, and the overview names the same
 * controller. If storage fails, the tab that opened the session can still use its in-memory
 * record. Without a record, the answer is no.
 */
export function isSessionForAddress(me: PortalMe, organizationSlug: string): boolean {
  const record = readPortalSessionRecord();
  return (
    record !== null &&
    record.organizationSlug.toLowerCase() === organizationSlug.toLowerCase() &&
    record.organizationName === me.controller.organization_name &&
    record.businessUnitName === me.controller.business_unit_name
  );
}

/** `GET /v1/portal/me`. A `401` means there is no portal session. */
export function fetchPortalMe(signal?: AbortSignal, client: ApiClient = portalClient): Promise<PortalMe> {
  return client.GET("/v1/portal/me", signal ? { signal } : {});
}

/**
 * Who an overview belongs to: the candidate's stable fields and their controller. The portal cookie
 * is shared by every tab of the browser, so the candidate signed in can change under an open page.
 */
export function isSamePortalCandidate(a: PortalMe, b: PortalMe): boolean {
  return (
    a.candidate.email.trim().toLowerCase() === b.candidate.email.trim().toLowerCase() &&
    a.candidate.full_name === b.candidate.full_name &&
    a.controller.organization_name === b.controller.organization_name &&
    a.controller.business_unit_name === b.controller.business_unit_name
  );
}

/**
 * The overview's query function: `GET /v1/portal/me`. When it answers for another candidate than
 * the cached overview (another tab signed in), everything the portal loaded for the earlier one is
 * forgotten first.
 */
export async function loadPortalMe(
  queryClient: QueryClient,
  signal?: AbortSignal,
  client: ApiClient = portalClient,
): Promise<PortalMe | null> {
  const cached = queryClient.getQueryData<PortalMe>(PORTAL_ME_QUERY_KEY);
  try {
    const me = await fetchPortalMe(signal, client);
    if (!signal?.aborted && cached && !isSamePortalCandidate(cached, me)) {
      forgetInMemoryPortalSessionRecord();
      forgetPortalCandidate(queryClient);
    }
    return me;
  } catch (error) {
    if (!isSignedOutOfPortal(error)) {
      throw error;
    }
    if (!signal?.aborted) {
      forgetInMemoryPortalSessionRecord();
      if (cached) {
        forgetPortalCandidate(queryClient);
      }
    }
    return null;
  }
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

/**
 * A consent receipt, read again each time its page opens or the tab regains focus: a receipt never
 * changes, but who may read it does. It leaves the cache as soon as no page shows it.
 */
export function portalReceiptQuery(consentId: string, client: ApiClient = portalClient) {
  return queryOptions({
    queryKey: portalReceiptQueryKey(consentId),
    queryFn: ({ signal }) => readForSession(() => fetchConsentReceipt(consentId, signal, client)),
    staleTime: 0,
    gcTime: 0,
    refetchOnWindowFocus: true,
  });
}

/** `GET /v1/portal/export`: the candidate's own data, as one JSON document (spec §7.5). */
export function fetchPortalExport(signal?: AbortSignal, client: ApiClient = portalClient): Promise<CandidateExport> {
  return client.GET("/v1/portal/export", signal ? { signal } : {});
}

/**
 * Downloads the export and hands it to `save`, for the session that started it only: a sign-out,
 * an ended session, an erasure, or a sign-in that replaced it, in this tab or another, cancels the
 * request, and an answer that still arrives after that is dropped: the session is checked again
 * right before the file is saved. Resolves `true` once saved, `false` when cancelled. The document
 * itself is never returned, so it stays out of the mutation cache.
 */
export async function downloadPortalExport(
  queryClient: QueryClient,
  save: (data: CandidateExport) => void,
  client: ApiClient = portalClient,
): Promise<boolean> {
  const session = portalSession(queryClient);
  const epoch = getPortalSessionEpoch(queryClient);
  const controller = new AbortController();
  session.exports.add(controller);
  try {
    const data = await fetchPortalExport(controller.signal, client);
    if (getPortalSessionEpoch(queryClient) !== epoch) {
      return false;
    }
    save(data);
    return true;
  } catch (error) {
    if (controller.signal.aborted) {
      return false;
    }
    throw error;
  } finally {
    session.exports.delete(controller);
  }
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

/**
 * A privacy request, read again each time its page opens or the tab regains focus, since an answer
 * can arrive at any time and who may read it can change. It leaves the cache as soon as no page
 * shows it.
 */
export function portalRequestQuery(requestId: string, client: ApiClient = portalClient) {
  return queryOptions({
    queryKey: portalRequestQueryKey(requestId),
    queryFn: ({ signal }) => readForSession(() => fetchPortalRequest(requestId, signal, client)),
    staleTime: 0,
    gcTime: 0,
    refetchOnWindowFocus: true,
  });
}

/** `POST /v1/portal/erasure` with the confirmation the candidate gave (spec §7.6). */
export function eraseMyData(client: ApiClient = portalClient): Promise<ErasureReceipt> {
  return client.POST("/v1/portal/erasure", { body: { confirm: true } });
}

/** The check before an erasure failed, so the erasure itself was never sent. */
export class ErasureNotSentError extends Error {
  override readonly name = "ErasureNotSentError";
}

/** The response is usable only while the session still matches the confirmation. */
export type ErasureOutcome = { kind: "erased"; receipt: ErasureReceipt } | { kind: "session-changed" };

/**
 * Rechecks the page's candidate and organization before sending the confirmation. The API uses
 * the cookie to identify the candidate. If the session changes while the request is in flight,
 * the page can no longer confirm the outcome for the candidate it showed.
 */
export async function eraseShownCandidate(
  queryClient: QueryClient,
  shown: PortalMe,
  organizationSlug: string,
  openingEpoch: string,
  client: ApiClient = portalClient,
): Promise<ErasureOutcome> {
  const changed = () => getPortalSessionEpoch(queryClient) !== openingEpoch;
  let current: PortalMe;
  try {
    current = await fetchPortalMe(undefined, client);
  } catch (error) {
    if (changed()) {
      return { kind: "session-changed" };
    }
    if (isSignedOutOfPortal(error)) {
      throw error;
    }
    throw new ErasureNotSentError("The check before the erasure failed", { cause: error });
  }
  if (changed() || !isSamePortalCandidate(shown, current) || !isSessionForAddress(current, organizationSlug)) {
    return { kind: "session-changed" };
  }
  try {
    const receipt = await eraseMyData(client);
    return changed() ? { kind: "session-changed" } : { kind: "erased", receipt };
  } catch (error) {
    if (changed()) {
      return { kind: "session-changed" };
    }
    throw error;
  }
}

/**
 * A completed erasure ended the session on the server: cancels the exports still on their way,
 * forgets everything the portal loaded and the session's organization, and tells the other tabs.
 */
export function endErasedPortalSession(queryClient: QueryClient): void {
  forgetPortalCandidate(queryClient);
  clearPortalSessionRecord();
  void queryClient.resetQueries({ queryKey: PORTAL_ME_QUERY_KEY });
  announcePortalSessionChange();
}

/** The review was sent, but the portal cannot tell whether the API saved it. */
export class ReviewSubmissionUnconfirmedError extends Error {
  override readonly name = "ReviewSubmissionUnconfirmedError";
}

/** Files a review request only while the opening session still matches the current overview. */
export async function requestReviewForShownCandidate(
  queryClient: QueryClient,
  shown: PortalMe,
  organizationSlug: string,
  openingEpoch: string,
  body: CreateReviewRequest,
  client: ApiClient = portalClient,
): Promise<PortalRequestEntry | null> {
  const changed = () => getPortalSessionEpoch(queryClient) !== openingEpoch;
  if (changed()) {
    return null;
  }
  const current = await fetchPortalMe(undefined, client);
  if (changed() || !isSamePortalCandidate(shown, current) || !isSessionForAddress(current, organizationSlug)) {
    return null;
  }
  let request: PortalRequestEntry;
  try {
    request = await createReviewRequest(body, client);
  } catch (error) {
    if (isApiError(error) && error.status >= 400 && error.status < 500 && error.status !== 408) {
      throw error;
    }
    throw new ReviewSubmissionUnconfirmedError("The review submission could not be confirmed", { cause: error });
  }
  if (changed()) {
    return null;
  }
  if (typeof request?.id !== "string" || !request.id) {
    throw new ReviewSubmissionUnconfirmedError("The review response did not include a request ID");
  }
  return request;
}

/**
 * Whether a failed erasure certainly erased nothing: the check before it failed, or the API refused
 * it (any `4xx`, such as `recent-sign-in-required`). A lost or unreadable answer, a timeout, or a
 * `5xx` leaves the result unknown.
 */
export function isErasureRefused(error: unknown): boolean {
  if (error instanceof ErasureNotSentError) {
    return true;
  }
  return isApiError(error) && error.status >= 400 && error.status < 500;
}

/**
 * `DELETE /v1/portal/sessions/current`, then forgets everything the portal loaded, here and in
 * every other tab. A pending export is cancelled before the request, so it cannot finish after the
 * candidate asked to sign out.
 */
export async function signOutOfPortal(queryClient: QueryClient, client: ApiClient = portalClient): Promise<void> {
  forgetPortalCandidate(queryClient);
  await client.DELETE("/v1/portal/sessions/current");
  endPortalSession(queryClient);
  clearPortalSessionRecord();
  announcePortalSessionChange();
}

/**
 * Drops the portal's cached data, so nothing of the candidate stays in memory. The overview is
 * reset rather than removed: a page that shows it asks the API again, gets `401`, and shows the
 * request form.
 */
export function endPortalSession(queryClient: QueryClient): void {
  forgetPortalCandidate(queryClient);
  void queryClient.resetQueries({ queryKey: PORTAL_ME_QUERY_KEY });
}

/** One portal session as this tab sees it: a counter that moves when it ends, and its exports in flight. */
type PortalSessionState = { epoch: number; exports: Set<AbortController>; listeners: Set<() => void> };

const portalSessions = new WeakMap<QueryClient, PortalSessionState>();

function portalSession(queryClient: QueryClient): PortalSessionState {
  let session = portalSessions.get(queryClient);
  if (!session) {
    session = { epoch: 0, exports: new Set(), listeners: new Set() };
    portalSessions.set(queryClient, session);
  }
  return session;
}

export function getPortalSessionEpoch(queryClient: QueryClient): string {
  return `${portalSession(queryClient).epoch}:${readPortalSessionVersion() ?? ""}`;
}

export function subscribeToPortalSession(queryClient: QueryClient, listener: () => void): () => void {
  const { listeners } = portalSession(queryClient);
  listeners.add(listener);
  return () => listeners.delete(listener);
}

/**
 * The session ended, or another replaced it: cancels the exports it started and drops the
 * requests and receipts it read. A page that shows one of them shows it no more, and reads it
 * again for the session there is now. The overview is left to the caller, which resets or
 * replaces it.
 */
export function forgetPortalCandidate(queryClient: QueryClient): void {
  const session = portalSession(queryClient);
  session.epoch += 1;
  for (const controller of session.exports) {
    controller.abort();
  }
  session.exports.clear();
  for (const listener of session.listeners) {
    listener();
  }
  void queryClient.resetQueries({ queryKey: ["portal", "receipt"] });
  void queryClient.resetQueries({ queryKey: ["portal", "request"] });
}
