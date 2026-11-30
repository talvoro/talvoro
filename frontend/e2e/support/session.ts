import { expect, type Page } from "@playwright/test";

import type { E2eAccount } from "./accounts";

/**
 * Signs the page's browser context in through the API, as a returning user's browser already holds
 * a session. The request carries the app's `Origin`, as the browser's own request would, so the
 * API's `Origin` check runs for real. The cookie lands in the context's cookie jar.
 */
export async function signInThroughApi(page: Page, appOrigin: string, account: E2eAccount): Promise<void> {
  const response = await page.request.post("/v1/auth/sessions", {
    headers: { Origin: appOrigin },
    data: { organization_slug: account.organizationSlug, email: account.email, password: account.password },
  });
  expect(response.status(), "sign-in through the API").toBe(200);
}

/** Ends the context's session in the API, as an expiry or a sign-out elsewhere would. */
export async function endSessionThroughApi(page: Page, appOrigin: string): Promise<void> {
  const response = await page.request.delete("/v1/auth/sessions/current", { headers: { Origin: appOrigin } });
  expect(response.status(), "sign-out through the API").toBe(204);
}
