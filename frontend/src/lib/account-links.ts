/**
 * The public account pages' API calls (multi-tenant workspaces spec §7.4, §7.5, §11 S7): looking up
 * and accepting an invitation, and requesting and confirming a password reset. Every token travels
 * in a request body (`link-token.ts`), never in a URL.
 */
import type { QueryClient } from "@tanstack/react-query";

import { type ApiClient, type ApiError, apiClient, isApiError } from "./api-client";
import type { components } from "./api-types.gen";
import { endSession, SESSION_QUERY_KEY, type Session } from "./session";

export type InvitationPreview = components["schemas"]["InvitationPreviewBody"];
export type AcceptInvitation = components["schemas"]["AcceptInvitation"];
export type PasswordResetRequest = components["schemas"]["PasswordResetRequest"];

/** An invitation or reset token that is unknown, expired, used, or revoked: one type for all four (spec §4). */
export const INVALID_TOKEN_TYPE = "urn:talvoro:problem:invalid-token";

/** Whether the API refused the link itself, rather than failing to answer. */
export function isInvalidLink(error: unknown): error is ApiError {
  return isApiError(error) && (error.type === INVALID_TOKEN_TYPE || error.status === 400);
}

/** `POST /v1/invitations/lookup`: the organization and email an invitation link is for. Changes nothing. */
export function lookUpInvitation(token: string, signal?: AbortSignal, client: ApiClient = apiClient) {
  return client.POST("/v1/invitations/lookup", { body: { token }, ...(signal ? { signal } : {}) });
}

/**
 * `POST /v1/invitations/accept`: creates the account and signs it in. The answer is the new
 * user's `Me`, which replaces whatever session the browser had before.
 */
export async function acceptInvitation(
  queryClient: QueryClient,
  body: AcceptInvitation,
  client: ApiClient = apiClient,
) {
  const me = await client.POST("/v1/invitations/accept", { body });
  endSession(queryClient);
  queryClient.setQueryData<Session>(SESSION_QUERY_KEY, me);
  return me;
}

/**
 * `POST /v1/auth/password-reset`. The API answers `202` whether or not the account exists, and
 * the page shows the same confirmation whatever happens (spec §11 S7 AC 3), so this never rejects:
 * a refusal (`429`, `422`) or a network failure tells the user nothing either.
 */
export async function requestPasswordReset(body: PasswordResetRequest, client: ApiClient = apiClient): Promise<void> {
  try {
    await client.POST("/v1/auth/password-reset", { body });
  } catch {
    // Deliberately ignored: see above.
  }
}

/** `POST /v1/auth/password-reset/confirm`: sets the password and ends every session of the user. */
export async function confirmPasswordReset(token: string, newPassword: string, client: ApiClient = apiClient) {
  await client.POST("/v1/auth/password-reset/confirm", { body: { token, new_password: newPassword } });
}
