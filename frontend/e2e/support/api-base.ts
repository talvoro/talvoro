/**
 * The base URL the API client sends requests to, resolved the way `buildUrl` in
 * `src/lib/api-client.ts` resolves it: an unset or empty `VITE_API_BASE_URL` means the app's origin
 * root. The client module reads `import.meta.env`, which only exists under Vite, so Playwright
 * cannot import it; `tests/api-base.test.ts` keeps this copy equal to the client.
 */
export function apiBaseUrl(appOrigin: string, configured: string | undefined = process.env.VITE_API_BASE_URL): string {
  const base = (configured ?? "").trim().replace(/\/+$/, "");
  return new URL(`${base}/`, appOrigin).toString();
}
