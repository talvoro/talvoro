/**
 * The `redirect` query parameter of the sign-in page (spec §11 S2, AC 2): after signing in, the app
 * opens it only when it is a path on the app's own origin. Anything else (another origin, a
 * protocol-relative `//host` URL, a backslash trick, a `javascript:` URL, or a relative path) is
 * ignored, so a crafted sign-in link cannot send a user to another site.
 */
const PLACEHOLDER_ORIGIN = "https://app.invalid";

/** The same-origin path, query, and fragment of `value`, or `undefined` when it is not one. */
export function safeRedirectPath(value: unknown): string | undefined {
  // Only `/` followed by something other than `/` or `\` is a path; browsers read `/\host` as `//host`.
  if (typeof value !== "string" || !/^\/(?![/\\])/.test(value)) {
    return undefined;
  }
  let url: URL;
  try {
    url = new URL(value, PLACEHOLDER_ORIGIN);
  } catch {
    return undefined;
  }
  return url.origin === PLACEHOLDER_ORIGIN ? `${url.pathname}${url.search}${url.hash}` : undefined;
}
