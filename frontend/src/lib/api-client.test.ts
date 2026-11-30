import { describe, expect, it, vi } from "vitest";

import {
  ApiError,
  buildUrl,
  createApiClient,
  HTTP_ERROR_TYPE,
  INVALID_RESPONSE_TYPE,
  isApiError,
  NETWORK_ERROR_TYPE,
} from "./api-client";

const ORIGIN = "http://app.test";

type FetchCall = { url: string; init: RequestInit };

function jsonResponse(body: unknown, init: ResponseInit = {}, type = "application/json"): Response {
  return new Response(JSON.stringify(body), { status: 200, ...init, headers: { "content-type": type } });
}

/** A client whose `fetch` records every call and answers with `respond`. */
function clientWith(respond: (call: FetchCall) => Promise<Response> | Response, baseUrl?: string) {
  const calls: FetchCall[] = [];
  const fetch = vi.fn(async (url: string, init: RequestInit) => {
    const call = { url, init };
    calls.push(call);
    return respond(call);
  });
  const client = createApiClient({ ...(baseUrl === undefined ? {} : { baseUrl }), origin: ORIGIN, fetch });
  return { client, calls };
}

async function rejection(promise: Promise<unknown>): Promise<unknown> {
  return promise.then(
    () => {
      throw new Error("expected the request to fail");
    },
    (error: unknown) => error,
  );
}

describe("buildUrl", () => {
  it("joins an absolute base URL and a path, with or without a trailing slash", () => {
    for (const base of ["http://api.test/v1", "http://api.test/v1/", "http://api.test/v1//"]) {
      for (const path of ["jobs", "/jobs"]) {
        expect(buildUrl(base, path, ORIGIN), `${base} + ${path}`).toBe("http://api.test/v1/jobs");
      }
    }
  });

  it("joins a host-only base URL", () => {
    expect(buildUrl("http://api.test", "/health", ORIGIN)).toBe("http://api.test/health");
    expect(buildUrl("http://api.test/", "health", ORIGIN)).toBe("http://api.test/health");
  });

  it("resolves a path-only base URL against the app's origin", () => {
    expect(buildUrl("/api", "jobs", ORIGIN)).toBe("http://app.test/api/jobs");
    expect(buildUrl("/api/", "/jobs", ORIGIN)).toBe("http://app.test/api/jobs");
  });

  it("uses the app's own origin when the base URL is unset or empty", () => {
    for (const base of [undefined, "", "  "]) {
      expect(buildUrl(base, "/jobs", ORIGIN), String(base)).toBe("http://app.test/jobs");
    }
  });

  it("keeps the query string of the path", () => {
    expect(buildUrl("http://api.test/v1/", "/jobs?page=2", ORIGIN)).toBe("http://api.test/v1/jobs?page=2");
  });
});

describe("createApiClient", () => {
  it("sends each method to the joined URL", async () => {
    const { client, calls } = clientWith(() => jsonResponse({}), "http://api.test/v1/");
    await client.get("/jobs");
    await client.post("/jobs", { title: "Engineer" });
    await client.put("/jobs/1", { title: "Engineer" });
    await client.patch("/jobs/1", { title: "Engineer" });
    await client.delete("/jobs/1");
    expect(calls.map(({ url, init }) => `${init.method} ${url}`)).toEqual([
      "GET http://api.test/v1/jobs",
      "POST http://api.test/v1/jobs",
      "PUT http://api.test/v1/jobs/1",
      "PATCH http://api.test/v1/jobs/1",
      "DELETE http://api.test/v1/jobs/1",
    ]);
  });

  it("sends requests to the app's own origin when no base URL is set", async () => {
    const { client, calls } = clientWith(() => jsonResponse({}));
    await client.get("/jobs");
    expect(calls[0]?.url).toBe("http://app.test/jobs");
  });

  it("falls back to the page origin when no origin is given", async () => {
    const fetch = vi.fn(async () => jsonResponse({}));
    vi.stubGlobal("location", { origin: "http://page.test" });
    try {
      await createApiClient({ fetch }).get("/jobs");
    } finally {
      vi.unstubAllGlobals();
    }
    expect(fetch).toHaveBeenCalledWith("http://page.test/jobs", expect.anything());
  });

  it("sends JSON bodies with JSON headers, and no body or content type without one", async () => {
    const { client, calls } = clientWith(() => jsonResponse({}));
    await client.post("/jobs", { title: "Engineer", remote: true });
    await client.get("/jobs", { headers: { "x-request-id": "abc" } });

    const [post, get] = calls as [FetchCall, FetchCall];
    expect(post.init.body).toBe('{"title":"Engineer","remote":true}');
    expect(post.init.headers).toMatchObject({
      "content-type": "application/json",
      accept: "application/json, application/problem+json",
    });
    expect(get.init.body).toBeUndefined();
    expect(get.init.headers).not.toHaveProperty("content-type");
    expect(get.init.headers).toMatchObject({ "x-request-id": "abc" });
  });

  it("parses a JSON response into the requested type", async () => {
    const { client } = clientWith(() => jsonResponse({ id: "job_1", openings: 2 }));
    const job = await client.get<{ id: string; openings: number }>("/jobs/job_1");
    expect(job).toEqual({ id: "job_1", openings: 2 });
  });

  it("returns undefined for an empty response", async () => {
    const { client } = clientWith(() => new Response(null, { status: 204 }));
    await expect(client.delete("/jobs/1")).resolves.toBeUndefined();
  });

  it("rejects a 2xx body that is not JSON", async () => {
    const { client } = clientWith(
      () => new Response("<html>oops</html>", { status: 200, headers: { "content-type": "text/html" } }),
    );
    const error = await rejection(client.get("/jobs"));
    expect(error).toBeInstanceOf(ApiError);
    expect(error).toMatchObject({ type: INVALID_RESPONSE_TYPE, status: 200 });
    expect(JSON.stringify({ ...(error as ApiError), message: (error as ApiError).message })).not.toContain("oops");
  });

  it("rejects malformed JSON", async () => {
    const { client } = clientWith(
      () => new Response("{not json", { status: 200, headers: { "content-type": "application/json" } }),
    );
    await expect(client.get("/jobs")).rejects.toMatchObject({ type: INVALID_RESPONSE_TYPE, status: 200 });
  });

  it("maps RFC 7807 Problem Details to an ApiError with every member", async () => {
    const problem = {
      type: "https://talvoro.dev/problems/job-closed",
      title: "Job is closed",
      status: 409,
      detail: "The job stopped accepting applications.",
      instance: "/jobs/job_1",
      internalTrace: "secret stack",
    };
    const { client } = clientWith(() => jsonResponse(problem, { status: 409 }, "application/problem+json"));
    const error = await rejection(client.post("/jobs/job_1/applications", {}));

    expect(isApiError(error)).toBe(true);
    const apiError = error as ApiError;
    expect(apiError).toMatchObject({
      name: "ApiError",
      type: problem.type,
      title: problem.title,
      status: 409,
      detail: problem.detail,
      instance: problem.instance,
      message: "409 Job is closed",
    });
    // Extension members are dropped, so nothing else from the body travels with the error.
    expect(Object.values(apiError)).not.toContain(problem.internalTrace);
    expect(apiError.message).not.toContain(problem.detail);
  });

  it("accepts a content type with parameters and fills missing Problem Details members", async () => {
    const { client } = clientWith(
      () =>
        new Response(JSON.stringify({ detail: 42 }), {
          status: 422,
          statusText: "Unprocessable Content",
          headers: { "content-type": "application/problem+json; charset=utf-8" },
        }),
    );
    const error = (await rejection(client.get("/jobs"))) as ApiError;
    expect(error).toMatchObject({ type: HTTP_ERROR_TYPE, title: "Unprocessable Content", status: 422 });
    expect(error.detail).toBeUndefined();
    expect(error.instance).toBeUndefined();
  });

  it("trusts the HTTP status over the Problem Details status member", async () => {
    const { client } = clientWith(() =>
      jsonResponse(
        { type: "about:blank", title: "Not found", status: 200 },
        { status: 404 },
        "application/problem+json",
      ),
    );
    await expect(client.get("/jobs/x")).rejects.toMatchObject({ status: 404, title: "Not found" });
  });

  it("maps a non-JSON error response to a generic ApiError without its body", async () => {
    const { client } = clientWith(
      () =>
        new Response("<h1>Bad Gateway from proxy-17</h1>", {
          status: 502,
          statusText: "Bad Gateway",
          headers: { "content-type": "text/html" },
        }),
    );
    const error = (await rejection(client.get("/jobs"))) as ApiError;
    expect(error).toBeInstanceOf(ApiError);
    expect(error).toMatchObject({
      type: HTTP_ERROR_TYPE,
      title: "Bad Gateway",
      status: 502,
      message: "502 Bad Gateway",
    });
    expect(JSON.stringify({ ...error, message: error.message })).not.toContain("proxy-17");
  });

  it("maps a plain JSON error response (not Problem Details) to a generic ApiError", async () => {
    const { client } = clientWith(() => jsonResponse({ title: "ignored", secret: "x" }, { status: 500 }));
    await expect(client.get("/jobs")).rejects.toMatchObject({ type: HTTP_ERROR_TYPE, title: "HTTP 500", status: 500 });
  });

  it("maps an unparsable Problem Details body to a generic ApiError", async () => {
    const { client } = clientWith(
      () => new Response("{", { status: 400, headers: { "content-type": "application/problem+json" } }),
    );
    await expect(client.get("/jobs")).rejects.toMatchObject({ type: HTTP_ERROR_TYPE, status: 400 });
  });

  it("maps a network failure to an ApiError with status 0", async () => {
    const failure = new TypeError("fetch failed");
    const { client } = clientWith(() => Promise.reject(failure));
    const error = (await rejection(client.get("/jobs"))) as ApiError;
    expect(error).toBeInstanceOf(ApiError);
    expect(error).toMatchObject({ type: NETWORK_ERROR_TYPE, status: 0, message: "Network request failed" });
    expect(error.cause).toBe(failure);
  });

  it("passes the abort signal to fetch and rejects with the abort reason, not an ApiError", async () => {
    const controller = new AbortController();
    const { client, calls } = clientWith(
      ({ init }) =>
        new Promise<Response>((_resolve, reject) => {
          init.signal?.addEventListener("abort", () => reject(new DOMException("aborted", "AbortError")));
        }),
    );
    const pending = rejection(client.get("/jobs", { signal: controller.signal }));
    expect(calls[0]?.init.signal).toBe(controller.signal);

    controller.abort();
    const error = await pending;
    expect(error).not.toBeInstanceOf(ApiError);
    expect(error).toBeInstanceOf(DOMException);
    expect((error as DOMException).name).toBe("AbortError");
  });

  it("rejects with a custom abort reason", async () => {
    const controller = new AbortController();
    const reason = new Error("navigated away");
    controller.abort(reason);
    const { client } = clientWith(({ init }) => Promise.reject(init.signal?.reason));
    await expect(client.get("/jobs", { signal: controller.signal })).rejects.toBe(reason);
  });
});
