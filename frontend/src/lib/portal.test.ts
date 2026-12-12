import { QueryClient } from "@tanstack/react-query";

import { describe, expect, it } from "vitest";

import { ApiError, createApiClient, NETWORK_ERROR_TYPE } from "./api-client";
import {
  type CandidateExport,
  downloadPortalExport,
  ErasureNotSentError,
  endErasedPortalSession,
  endPortalSession,
  eraseShownCandidate,
  getPortalSessionEpoch,
  isErasureRefused,
  isSamePortalCandidate,
  isSessionForAddress,
  loadPortalMe,
  openPortalSession,
  PORTAL_ME_QUERY_KEY,
  type PortalMe,
  type PortalRead,
  type PortalRequestDetail,
  portalReceiptQueryKey,
  portalRequestQuery,
  portalRequestQueryKey,
  signOutOfPortal,
} from "./portal";

const BASE = "http://api.test";

type Handler = (request: Request) => Response | Promise<Response>;

/** A portal client whose answers come from `handlers`, by method and path; it records every call. */
function fakeClient(handlers: Record<string, Handler>) {
  const calls: string[] = [];
  const client = createApiClient({
    baseUrl: BASE,
    fetch: async (request) => {
      const key = `${request.method} ${new URL(request.url).pathname}`;
      calls.push(key);
      const handler = handlers[key];
      if (!handler) {
        throw new Error(`No fake answer for ${key}`);
      }
      return handler(request);
    },
  });
  return { client, calls };
}

function json(body: unknown, status = 200): Response {
  return new Response(JSON.stringify(body), { status, headers: { "content-type": "application/json" } });
}

function problem(status: number, type = "about:blank"): Response {
  return new Response(JSON.stringify({ type, title: "Problem", status }), {
    status,
    headers: { "content-type": "application/problem+json" },
  });
}

function me(email: string, fullName = "Ada Candidate"): PortalMe {
  return {
    ai_evaluations: [],
    candidate: { email, full_name: fullName, locale: "en-US" },
    consents: {
      ai_scoring: { status: "none" },
      interview_recording: { status: "none" },
      talent_pool: { status: "none" },
    },
    controller: { organization_name: "Acme", business_unit_name: "Workforce", country_code: "BR" },
    notices: {} as PortalMe["notices"],
    profile: { retention_until: "2027-12-01T00:00:00Z" } as PortalMe["profile"],
    requests: [],
  };
}

const EXPORT = { format: "talvoro.candidate-export", version: 1 } as unknown as CandidateExport;

/** An answer the test releases when it wants, for a request still in flight. */
function heldAnswer() {
  let release: (response: Response) => void = () => undefined;
  const answer = new Promise<Response>((resolve) => {
    release = resolve;
  });
  let started: () => void = () => undefined;
  const sent = new Promise<void>((resolve) => {
    started = resolve;
  });
  const handler: Handler = (request) =>
    new Promise<Response>((resolve, reject) => {
      request.signal.addEventListener("abort", () => reject(request.signal.reason));
      started();
      void answer.then(resolve);
    });
  return { handler, sent, release };
}

function cacheRequest(queryClient: QueryClient, id: string): void {
  const read: PortalRead<PortalRequestDetail> = {
    access: "granted",
    value: { id, message: "private text" } as PortalRequestDetail,
  };
  queryClient.setQueryData(portalRequestQuery(id).queryKey, read);
}

describe("portal export (spec §7.5)", () => {
  it("saves the export for the session that started it", async () => {
    const { client } = fakeClient({ "GET /v1/portal/export": () => json(EXPORT) });
    const saved: unknown[] = [];
    const result = await downloadPortalExport(new QueryClient(), (data) => saved.push(data), client);
    expect(result).toBe(true);
    expect(saved).toEqual([EXPORT]);
  });

  it.each([
    [
      "a sign-out",
      (queryClient: QueryClient, client: ReturnType<typeof fakeClient>["client"]) =>
        signOutOfPortal(queryClient, client),
    ],
    ["an ended session", (queryClient: QueryClient) => endPortalSession(queryClient)],
    ["a completed erasure", (queryClient: QueryClient) => endErasedPortalSession(queryClient)],
    [
      "a sign-in that replaces the session",
      (queryClient: QueryClient, client: ReturnType<typeof fakeClient>["client"]) =>
        openPortalSession(queryClient, "token", "acme", client),
    ],
  ])("cancels a pending export on %s, and saves nothing when the answer still arrives", async (_, end) => {
    const held = heldAnswer();
    const { client } = fakeClient({
      "GET /v1/portal/export": held.handler,
      "DELETE /v1/portal/sessions/current": () => new Response(null, { status: 204 }),
      "POST /v1/portal/sessions": () => json(me("other@example.com")),
    });
    const queryClient = new QueryClient();
    const saved: unknown[] = [];
    const pending = downloadPortalExport(queryClient, (data) => saved.push(data), client);
    await held.sent;
    await end(queryClient, client);
    held.release(json(EXPORT));
    expect(await pending).toBe(false);
    expect(saved).toEqual([]);
  });
});

describe("portal caches across sessions", () => {
  it("drops cached requests and receipts when a sign-in replaces the session", async () => {
    const { client } = fakeClient({ "POST /v1/portal/sessions": () => json(me("b@example.com")) });
    const queryClient = new QueryClient();
    cacheRequest(queryClient, "r1");
    queryClient.setQueryData(portalReceiptQueryKey("c1"), { access: "granted", value: {} });
    await openPortalSession(queryClient, "token", "acme", client);
    expect(queryClient.getQueryData(portalRequestQueryKey("r1"))).toBeUndefined();
    expect(queryClient.getQueryData(portalReceiptQueryKey("c1"))).toBeUndefined();
    expect(queryClient.getQueryData(PORTAL_ME_QUERY_KEY)).toEqual(me("b@example.com"));
  });

  it("drops cached requests when the overview now belongs to another candidate", async () => {
    const { client } = fakeClient({ "GET /v1/portal/me": () => json(me("b@example.com")) });
    const queryClient = new QueryClient();
    queryClient.setQueryData(PORTAL_ME_QUERY_KEY, me("a@example.com"));
    cacheRequest(queryClient, "r1");
    await loadPortalMe(queryClient, undefined, client);
    expect(queryClient.getQueryData(portalRequestQueryKey("r1"))).toBeUndefined();
  });

  it("keeps cached requests while the overview belongs to the same candidate", async () => {
    const { client } = fakeClient({ "GET /v1/portal/me": () => json(me("A@example.com ")) });
    const queryClient = new QueryClient();
    queryClient.setQueryData(PORTAL_ME_QUERY_KEY, me("a@example.com"));
    cacheRequest(queryClient, "r1");
    await loadPortalMe(queryClient, undefined, client);
    expect(queryClient.getQueryData(portalRequestQueryKey("r1"))).toBeDefined();
  });

  it.each([
    ["a different candidate", () => json(me("b@example.com"))],
    ["an expired session", () => problem(401)],
  ])("forgets the in-memory organization record when the overview finds %s", async (_, overview) => {
    const { client } = fakeClient({
      "POST /v1/portal/sessions": () => json(me("a@example.com")),
      "GET /v1/portal/me": overview,
    });
    const queryClient = new QueryClient();
    const opened = await openPortalSession(queryClient, "token", "acme", client);
    expect(isSessionForAddress(opened, "acme")).toBe(true);
    const current = await loadPortalMe(queryClient, undefined, client);
    expect(isSessionForAddress(current ?? opened, "acme")).toBe(false);
  });

  it.each([401, 404] as const)("replaces a cached request with the refusal on %i", async (status) => {
    const { client } = fakeClient({ "GET /v1/portal/requests/r1": () => problem(status) });
    const queryClient = new QueryClient();
    cacheRequest(queryClient, "r1");
    await queryClient.fetchQuery(portalRequestQuery("r1", client));
    expect(queryClient.getQueryData(portalRequestQueryKey("r1"))).toEqual({ access: "denied", status });
  });
});

describe("erasure of the candidate the page shows (spec §7.6)", () => {
  it("sends nothing when another candidate is signed in now", async () => {
    const { client, calls } = fakeClient({ "GET /v1/portal/me": () => json(me("b@example.com")) });
    const queryClient = new QueryClient();
    const outcome = await eraseShownCandidate(
      queryClient,
      me("a@example.com"),
      "acme",
      getPortalSessionEpoch(queryClient),
      client,
    );
    expect(outcome).toEqual({ kind: "session-changed" });
    expect(calls).toEqual(["GET /v1/portal/me"]);
  });

  it("erases when the candidate signed in is the one shown", async () => {
    const receipt = { request_id: "e1", status: "completed", erased_at: "2026-12-06T00:00:00Z" };
    const { client, calls } = fakeClient({
      "POST /v1/portal/sessions": () => json(me("a@example.com")),
      "GET /v1/portal/me": () => json(me("a@example.com")),
      "POST /v1/portal/erasure": () => json(receipt),
    });
    const queryClient = new QueryClient();
    const shown = await openPortalSession(queryClient, "token", "acme", client);
    expect(await eraseShownCandidate(queryClient, shown, "acme", getPortalSessionEpoch(queryClient), client)).toEqual({
      kind: "erased",
      receipt,
    });
    expect(calls).toEqual(["POST /v1/portal/sessions", "GET /v1/portal/me", "POST /v1/portal/erasure"]);
  });

  it("rejects as not sent when the check fails, and keeps a 401 as it is", async () => {
    const queryClient = new QueryClient();
    const epoch = getPortalSessionEpoch(queryClient);
    const down = fakeClient({ "GET /v1/portal/me": () => problem(503) });
    await expect(
      eraseShownCandidate(queryClient, me("a@example.com"), "acme", epoch, down.client),
    ).rejects.toBeInstanceOf(ErasureNotSentError);
    expect(down.calls).toEqual(["GET /v1/portal/me"]);
    const signedOut = fakeClient({ "GET /v1/portal/me": () => problem(401) });
    await expect(
      eraseShownCandidate(queryClient, me("a@example.com"), "acme", epoch, signedOut.client),
    ).rejects.toMatchObject({ status: 401 });
  });

  it("says nothing was erased only after a definitive refusal", () => {
    expect(isErasureRefused(new ErasureNotSentError("check failed"))).toBe(true);
    expect(
      isErasureRefused(new ApiError({ type: "urn:talvoro:problem:recent-sign-in-required", title: "", status: 403 })),
    ).toBe(true);
    expect(isErasureRefused(new ApiError({ type: "about:blank", title: "", status: 409 }))).toBe(true);
    // A lost answer, a server failure, an unreadable answer, or a cancelled request: unknown.
    expect(isErasureRefused(new ApiError({ type: NETWORK_ERROR_TYPE, title: "", status: 0 }))).toBe(false);
    expect(isErasureRefused(new ApiError({ type: "about:blank", title: "", status: 502 }))).toBe(false);
    expect(
      isErasureRefused(new ApiError({ type: "urn:talvoro:problem:invalid-response", title: "", status: 200 })),
    ).toBe(false);
    expect(isErasureRefused(new DOMException("Timed out", "TimeoutError"))).toBe(false);
  });
});

describe("portal identity", () => {
  it("compares the email case-insensitively and the controller exactly", () => {
    expect(isSamePortalCandidate(me("a@example.com"), me(" A@Example.com"))).toBe(true);
    expect(isSamePortalCandidate(me("a@example.com"), me("b@example.com"))).toBe(false);
    expect(isSamePortalCandidate(me("a@example.com"), me("a@example.com", "Grace"))).toBe(false);
  });
});
