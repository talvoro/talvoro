import { QueryClient } from "@tanstack/react-query";

import { describe, expect, it, vi } from "vitest";

import { type ApiClient, createApiClient } from "./api-client";
import { READINESS_QUERY_KEY, readinessQueryOptions } from "./readiness";

const READY = { status: "ready", checks: [{ name: "database", status: "pass" }] } as const;

function fakeClient(respond: () => Response): { client: ApiClient; requests: Request[] } {
  const requests: Request[] = [];
  const client = createApiClient({
    origin: "http://app.test",
    fetch: async (request) => {
      requests.push(request);
      return respond();
    },
  });
  return { client, requests };
}

describe("readiness query", () => {
  it("asks the API's /readyz through the generated client and keeps the body", async () => {
    const { client, requests } = fakeClient(
      () => new Response(JSON.stringify(READY), { headers: { "content-type": "application/json" } }),
    );
    const queryClient = new QueryClient();
    await expect(queryClient.fetchQuery(readinessQueryOptions(client))).resolves.toEqual(READY);
    expect(requests.map(({ method, url }) => `${method} ${url}`)).toEqual(["GET http://app.test/readyz"]);
    expect(queryClient.getQueryData(READINESS_QUERY_KEY)).toEqual(READY);
  });

  it("passes React Query's abort signal, so a cancelled probe stops its request", async () => {
    const GET = vi.fn(async (_path: "/readyz", _init?: { signal?: AbortSignal }) => READY);
    await new QueryClient().fetchQuery(readinessQueryOptions({ GET } as unknown as ApiClient));
    expect(GET).toHaveBeenCalledWith("/readyz", { signal: expect.any(AbortSignal) });
  });
});
