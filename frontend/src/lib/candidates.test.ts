import { QueryClient } from "@tanstack/react-query";

import { describe, expect, it } from "vitest";

import { ApiError, createApiClient } from "./api-client";
import { CONFLICT_TYPE, VALIDATION_FAILED_TYPE } from "./business-units";
import {
  type Candidate,
  candidateAiAuditQueryOptions,
  candidateFieldErrors,
  candidatesQueryOptions,
  isResolvable,
  type PrivacyRequest,
  resolveReview,
} from "./candidates";

const UNIT = "11111111-1111-4111-8111-111111111111";
const CANDIDATE = "22222222-2222-4222-8222-222222222222";

function json(body: unknown, status = 200): Response {
  return new Response(JSON.stringify(body), { status, headers: { "Content-Type": "application/json" } });
}

/** A client whose `fetch` answers each request with `answer` and records it. */
function recordingClient(answer: (request: Request) => Response | Promise<Response>) {
  const requests: Request[] = [];
  const client = createApiClient({
    origin: "https://app.example.com",
    fetch: async (request) => {
      requests.push(request.clone());
      return answer(request);
    },
  });
  return { client, requests };
}

function request(overrides: Partial<PrivacyRequest>): PrivacyRequest {
  return {
    id: "r1",
    candidate_id: CANDIDATE,
    business_unit_id: UNIT,
    kind: "human_review",
    status: "open",
    requested_by: "candidate",
    created_at: "2026-12-01T00:00:00Z",
    due_at: "2026-12-31T00:00:00Z",
    overdue: false,
    ...overrides,
  };
}

describe("candidatesQueryOptions", () => {
  it("follows next_cursor until the last page, newest first", async () => {
    const pages: Record<string, { items: Candidate[]; next_cursor: string | null }> = {
      "": { items: [{ id: "c3" } as Candidate, { id: "c2" } as Candidate], next_cursor: "n1" },
      n1: { items: [{ id: "c1" } as Candidate], next_cursor: null },
    };
    const { client, requests } = recordingClient((req) =>
      json(pages[new URL(req.url).searchParams.get("cursor") ?? ""]),
    );

    const list = await new QueryClient().fetchQuery(candidatesQueryOptions(UNIT, client));

    expect(list.items.map(({ id }) => id)).toEqual(["c3", "c2", "c1"]);
    expect(requests.map((req) => new URL(req.url).pathname + new URL(req.url).search)).toEqual([
      `/v1/business-units/${UNIT}/candidates?limit=100`,
      `/v1/business-units/${UNIT}/candidates?limit=100&cursor=n1`,
    ]);
  });
});

describe("candidateAiAuditQueryOptions", () => {
  it("asks the AI audit log for one candidate of one unit, every page", async () => {
    const { client, requests } = recordingClient((req) =>
      json(
        new URL(req.url).searchParams.get("cursor")
          ? { items: [{ id: "e1" }], next_cursor: null }
          : { items: [{ id: "e2" }], next_cursor: "n1" },
      ),
    );

    const entries = await new QueryClient().fetchQuery(candidateAiAuditQueryOptions(UNIT, CANDIDATE, client));

    expect(entries.items.map(({ id }) => id)).toEqual(["e2", "e1"]);
    const first = new URL(requests[0]?.url ?? "");
    expect(first.pathname).toBe("/v1/ai-audit-logs");
    expect(Object.fromEntries(first.searchParams)).toEqual({
      candidate_id: CANDIDATE,
      business_unit_id: UNIT,
      limit: "100",
    });
  });
});

describe("resolveReview", () => {
  it("posts the outcome and the answer to the request's unit, then reloads every request list", async () => {
    const { client, requests } = recordingClient(() => json(request({ status: "completed", resolution: "changed" })));
    const queryClient = new QueryClient();
    queryClient.setQueryData(["privacy-requests", "register"], { items: [] });
    queryClient.setQueryData(["privacy-requests", "unit", UNIT], { items: [] });

    const resolved = await resolveReview(
      queryClient,
      request({}),
      { resolution: "changed", response: "We looked again." },
      client,
    );

    expect(resolved.status).toBe("completed");
    const [sent] = requests;
    expect(sent?.method).toBe("POST");
    expect(new URL(sent?.url ?? "").pathname).toBe(`/v1/business-units/${UNIT}/privacy-requests/r1/resolve`);
    expect(await sent?.json()).toEqual({ resolution: "changed", response: "We looked again." });
    expect(queryClient.getQueryState(["privacy-requests", "register"])?.isInvalidated).toBe(true);
    expect(queryClient.getQueryState(["privacy-requests", "unit", UNIT])?.isInvalidated).toBe(true);
  });
});

describe("isResolvable", () => {
  it("is true only for an open human review or dispute", () => {
    expect(isResolvable(request({ kind: "human_review" }))).toBe(true);
    expect(isResolvable(request({ kind: "dispute" }))).toBe(true);
    expect(isResolvable(request({ kind: "export" }))).toBe(false);
    expect(isResolvable(request({ kind: "erasure" }))).toBe(false);
    expect(isResolvable(request({ status: "completed" }))).toBe(false);
    expect(isResolvable(request({ status: "rejected" }))).toBe(false);
  });
});

describe("candidateFieldErrors", () => {
  it("keeps each error's code at its form field and leaves the others", () => {
    const error = new ApiError({
      type: VALIDATION_FAILED_TYPE,
      title: "Validation failed",
      status: 422,
      errors: [
        { pointer: "/full_name", code: "full_name.invalid_length", message: "Invalid." },
        { pointer: "/phone", code: "phone.invalid_format", message: "Invalid." },
        { pointer: "/country_code", code: "country_code.unknown", message: "Invalid." },
      ],
    });
    expect(candidateFieldErrors(error)).toEqual([
      { field: "full_name", code: "full_name.invalid_length" },
      { field: "phone", code: "phone.invalid_format" },
    ]);
  });

  it("returns nothing for other problems", () => {
    expect(candidateFieldErrors(new ApiError({ type: CONFLICT_TYPE, title: "Conflict", status: 409 }))).toEqual([]);
  });
});
