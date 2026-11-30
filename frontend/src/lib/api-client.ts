/**
 * Typed client for the Talvoro API (spec section 8).
 *
 * - Request and response bodies are JSON.
 * - Non-2xx responses become an `ApiError`. RFC 7807 Problem Details (`application/problem+json`)
 *   keep their `type`, `title`, `status`, `detail`, and `instance`; any other error response and
 *   any network failure gets a generic `type`. The raw response body is never kept.
 * - An aborted request rejects with the signal's abort reason, so callers (and React Query) can
 *   tell a cancellation from a failure.
 * - The client never logs request or response bodies, tokens, or personal data.
 */

/** RFC 7807: "about:blank" means the problem has no meaning beyond its HTTP status. */
export const HTTP_ERROR_TYPE = "about:blank";
/** The request never got an HTTP response (DNS, TLS, refused connection, CORS). */
export const NETWORK_ERROR_TYPE = "urn:talvoro:problem:network";
/** A 2xx response whose body is not valid JSON. */
export const INVALID_RESPONSE_TYPE = "urn:talvoro:problem:invalid-response";

/** The RFC 7807 members the client keeps. Extension members are dropped. */
export type ProblemDetails = {
  type: string;
  title: string;
  /** HTTP status, or 0 when no response arrived. */
  status: number;
  detail?: string;
  instance?: string;
};

export class ApiError extends Error implements ProblemDetails {
  override readonly name = "ApiError";
  readonly type: string;
  readonly title: string;
  readonly status: number;
  readonly detail?: string;
  readonly instance?: string;

  constructor(problem: ProblemDetails, options?: { cause?: unknown }) {
    // The message carries the status and title only, never a body or a URL with query data.
    super(problem.status > 0 ? `${problem.status} ${problem.title}` : problem.title, options);
    this.type = problem.type;
    this.title = problem.title;
    this.status = problem.status;
    if (problem.detail !== undefined) {
      this.detail = problem.detail;
    }
    if (problem.instance !== undefined) {
      this.instance = problem.instance;
    }
  }
}

export function isApiError(error: unknown): error is ApiError {
  return error instanceof ApiError;
}

export type RequestOptions = {
  signal?: AbortSignal;
  headers?: Record<string, string>;
};

type FetchFunction = (input: string, init: RequestInit) => Promise<Response>;

export type ApiClientConfig = {
  /** `VITE_API_BASE_URL`: absolute, or a path on the app's origin. Empty or unset means the origin. */
  baseUrl?: string;
  /** The origin relative base URLs resolve against. Defaults to the page's origin. */
  origin?: string;
  fetch?: FetchFunction;
};

export type ApiClient = {
  get<T>(path: string, options?: RequestOptions): Promise<T>;
  post<T>(path: string, body?: unknown, options?: RequestOptions): Promise<T>;
  put<T>(path: string, body?: unknown, options?: RequestOptions): Promise<T>;
  patch<T>(path: string, body?: unknown, options?: RequestOptions): Promise<T>;
  delete<T>(path: string, options?: RequestOptions): Promise<T>;
};

/**
 * Joins the base URL and a request path with exactly one `/` between them, whether or not the
 * base ends with `/` or the path starts with one, then resolves the result against `origin`.
 */
export function buildUrl(baseUrl: string | undefined, path: string, origin: string): string {
  const base = (baseUrl ?? "").trim().replace(/\/+$/, "");
  const relative = path.replace(/^\/+/, "");
  return new URL(`${base}/${relative}`, origin).toString();
}

const JSON_TYPE = /^application\/(?:[\w.+-]+\+)?json\b/i;
const PROBLEM_TYPE = /^application\/problem\+json\b/i;

function contentType(response: Response): string {
  return response.headers.get("content-type") ?? "";
}

function optionalString(value: unknown): string | undefined {
  return typeof value === "string" ? value : undefined;
}

function statusTitle(response: Response): string {
  return response.statusText.trim() || `HTTP ${response.status}`;
}

/** Reads the RFC 7807 members of an error response. Anything else in the body is ignored. */
async function toApiError(response: Response): Promise<ApiError> {
  const generic: ProblemDetails = { type: HTTP_ERROR_TYPE, title: statusTitle(response), status: response.status };
  if (!PROBLEM_TYPE.test(contentType(response))) {
    return new ApiError(generic);
  }
  let body: unknown;
  try {
    body = await response.json();
  } catch {
    return new ApiError(generic);
  }
  if (!body || typeof body !== "object" || Array.isArray(body)) {
    return new ApiError(generic);
  }
  const problem = body as Record<string, unknown>;
  const detail = optionalString(problem.detail);
  const instance = optionalString(problem.instance);
  return new ApiError({
    type: optionalString(problem.type) || HTTP_ERROR_TYPE,
    title: optionalString(problem.title) || generic.title,
    // RFC 7807 section 3.1: the status member is advisory; the HTTP status is authoritative.
    status: response.status,
    ...(detail === undefined ? {} : { detail }),
    ...(instance === undefined ? {} : { instance }),
  });
}

async function readBody<T>(response: Response): Promise<T> {
  const text = await response.text();
  if (text.trim() === "") {
    return undefined as T;
  }
  if (!JSON_TYPE.test(contentType(response))) {
    throw new ApiError({ type: INVALID_RESPONSE_TYPE, title: "Unexpected response type", status: response.status });
  }
  try {
    return JSON.parse(text) as T;
  } catch (cause) {
    throw new ApiError(
      { type: INVALID_RESPONSE_TYPE, title: "Invalid JSON response", status: response.status },
      { cause },
    );
  }
}

function isAbort(error: unknown, signal: AbortSignal | undefined): boolean {
  return signal?.aborted === true || (error instanceof DOMException && error.name === "AbortError");
}

function defaultOrigin(): string {
  return globalThis.location?.origin ?? "http://localhost";
}

export function createApiClient(config: ApiClientConfig = {}): ApiClient {
  const doFetch: FetchFunction = config.fetch ?? ((input, init) => globalThis.fetch(input, init));

  async function request<T>(method: string, path: string, body: unknown, options: RequestOptions = {}): Promise<T> {
    const url = buildUrl(config.baseUrl, path, config.origin ?? defaultOrigin());
    const headers: Record<string, string> = { accept: "application/json, application/problem+json" };
    if (body !== undefined) {
      headers["content-type"] = "application/json";
    }
    const init: RequestInit = {
      method,
      headers: { ...headers, ...options.headers },
      ...(body === undefined ? {} : { body: JSON.stringify(body) }),
      ...(options.signal ? { signal: options.signal } : {}),
    };

    let response: Response;
    try {
      response = await doFetch(url, init);
    } catch (error) {
      if (isAbort(error, options.signal)) {
        throw options.signal?.reason ?? error;
      }
      throw new ApiError({ type: NETWORK_ERROR_TYPE, title: "Network request failed", status: 0 }, { cause: error });
    }
    if (!response.ok) {
      throw await toApiError(response);
    }
    return readBody<T>(response);
  }

  return {
    get: (path, options) => request("GET", path, undefined, options),
    post: (path, body, options) => request("POST", path, body, options),
    put: (path, body, options) => request("PUT", path, body, options),
    patch: (path, body, options) => request("PATCH", path, body, options),
    delete: (path, options) => request("DELETE", path, undefined, options),
  };
}

/** The app's client, pointed at `VITE_API_BASE_URL` or, when it is unset, the app's own origin. */
export const apiClient = createApiClient({ baseUrl: import.meta.env.VITE_API_BASE_URL });
