/**
 * The browser session (multi-tenant workspaces spec §7.3, §11 S2). The session itself is the
 * `__Host-talvoro_session` cookie, which is `HttpOnly`: the app never reads it. What the app knows
 * is the answer of `GET /v1/me`, kept in React Query under `SESSION_QUERY_KEY`:
 *
 * - a `Me`: signed in;
 * - `null`: signed out (the API answered `401`);
 * - nothing cached yet: unknown until the first route guard asks.
 *
 * Every call goes through the generated client.
 */
import { type QueryClient, queryOptions } from "@tanstack/react-query";

import { type ApiClient, type ApiError, apiClient, isApiError, onApiError } from "./api-client";
import type { components } from "./api-types.gen";

export type Me = components["schemas"]["Me"];
export type SignInRequest = components["schemas"]["SignInRequest"];
/** `null` means signed out. */
export type Session = Me | null;

export const SESSION_QUERY_KEY = ["session"] as const;

/** No session, or it expired or ended (spec §4). */
export const UNAUTHENTICATED_TYPE = "urn:talvoro:problem:unauthenticated";
/** Sign-in failed. One body for every cause (spec §4). */
export const INVALID_CREDENTIALS_TYPE = "urn:talvoro:problem:invalid-credentials";

/**
 * `GET /v1/me`. A `401` resolves to `null` (signed out) instead of failing. The answer is stale at
 * once, so each guarded navigation checks the session again in the background (see `loadSession`).
 */
export function sessionQueryOptions(client: ApiClient = apiClient) {
  return queryOptions({
    queryKey: SESSION_QUERY_KEY,
    queryFn: async ({ signal }): Promise<Session> => {
      try {
        return await client.GET("/v1/me", { signal });
      } catch (error) {
        if (isApiError(error) && error.status === 401) {
          return null;
        }
        throw error;
      }
    },
    staleTime: 0,
  });
}

/**
 * The session for an app route guard: the cached answer at once, checked again in the background,
 * or the API's answer when nothing is cached. A background check that finds the session gone
 * triggers the expiry handling of `watchSessionExpiry`.
 */
export function loadSession(queryClient: QueryClient, client: ApiClient = apiClient): Promise<Session> {
  return queryClient.ensureQueryData({ ...sessionQueryOptions(client), revalidateIfStale: true });
}

/** The session for the sign-in page's guard: the cached answer, or the API's when nothing is cached. */
export function peekSession(queryClient: QueryClient, client: ApiClient = apiClient): Promise<Session> {
  return queryClient.ensureQueryData(sessionQueryOptions(client));
}

/** Forgets every cached answer of the signed-in user and records the session as signed out. */
export function endSession(queryClient: QueryClient): void {
  queryClient.removeQueries({ predicate: (query) => query.queryKey[0] !== SESSION_QUERY_KEY[0] });
  queryClient.setQueryData<Session>(SESSION_QUERY_KEY, null);
}

/** `POST /v1/auth/sessions`. On success the API sets the cookie and the answer becomes the session. */
export async function signIn(queryClient: QueryClient, request: SignInRequest, client: ApiClient = apiClient) {
  const me = await client.POST("/v1/auth/sessions", { body: request });
  endSession(queryClient);
  queryClient.setQueryData<Session>(SESSION_QUERY_KEY, me);
  return me;
}

/** `DELETE /v1/auth/sessions/current`. The API ends the session and clears the cookie. */
export async function signOut(queryClient: QueryClient, client: ApiClient = apiClient): Promise<void> {
  await client.DELETE("/v1/auth/sessions/current");
  endSession(queryClient);
}

/** Whether an API error means the caller's session is gone (expired, ended, or revoked). */
export function isSessionGone(error: ApiError): boolean {
  return error.status === 401 && error.type === UNAUTHENTICATED_TYPE;
}

/**
 * AC 6: a `401 unauthenticated` from any API call while signed in ends the session in the app and
 * calls `onExpired` once. The session is recorded as signed out before `onExpired` runs, so the
 * `401`s that follow (other calls still in flight, the sign-in page's own check) are not handled
 * again: there is no redirect loop. Returns the unsubscribe function.
 */
export function watchSessionExpiry(
  queryClient: QueryClient,
  onExpired: () => void,
  subscribe: (listener: (error: ApiError) => void) => () => void = onApiError,
): () => void {
  return subscribe((error) => {
    if (!isSessionGone(error) || !queryClient.getQueryData<Session>(SESSION_QUERY_KEY)) {
      return;
    }
    endSession(queryClient);
    onExpired();
  });
}
