/**
 * Proves the page monitor every scenario relies on: it fails a test on any undeclared same-origin
 * or API response with status >= 400, and it watches the base the API client actually uses.
 */
import { expect, type Page, test } from "@playwright/test";

import { apiBaseUrl } from "./support/api-base";
import { PageMonitor } from "./support/audits";

const MISSING = "/__monitor-probe/missing";
const BROKEN = "/__monitor-probe/broken";
const HEALTH = "/health";

function appOrigin(baseURL: string | undefined): string {
  if (!baseURL) {
    throw new Error("The Playwright config must set `use.baseURL`.");
  }
  return new URL(baseURL).origin;
}

async function openApp(page: Page): Promise<void> {
  await page.goto("/");
  await expect(page.getByTestId("app-sidebar")).toBeVisible();
}

/** Sends `fetch` requests from the page, as the API client would, and waits for every response. */
async function fetchFromPage(page: Page, monitor: PageMonitor, paths: string[]): Promise<void> {
  const statuses = await page.evaluate(
    (urls) => Promise.all(urls.map((url) => fetch(url).then((response) => response.status))),
    paths,
  );
  expect(statuses).toHaveLength(paths.length);
  await monitor.idle();
}

test.describe("Page monitor", () => {
  test.beforeEach(async ({ page }) => {
    await page.route(`**${MISSING}`, (route) => route.fulfill({ status: 404, body: "" }));
    await page.route(`**${BROKEN}`, (route) => route.fulfill({ status: 500, body: "" }));
    await page.route(`**${HEALTH}`, (route) =>
      route.fulfill({ status: 200, contentType: "application/json", body: '{"status":"ok"}' }),
    );
  });

  test("fails on a 404 and on a 500 from a stubbed same-origin route", async ({ page, baseURL }) => {
    const origin = appOrigin(baseURL);
    const monitor = new PageMonitor(page, origin);
    await openApp(page);
    await monitor.idle();
    // Loading the app itself produces no error response.
    expect(() => monitor.expectNoErrorResponses()).not.toThrow();

    await fetchFromPage(page, monitor, [MISSING, BROKEN]);

    const unexpected = [...monitor.unexpectedErrorResponses()].sort((a, b) => a.status - b.status);
    expect(unexpected).toEqual([
      { url: `${origin}${MISSING}`, status: 404 },
      { url: `${origin}${BROKEN}`, status: 500 },
    ]);
    expect(() => monitor.expectNoErrorResponses()).toThrow(/status >= 400/);
  });

  test("passes a 4xx only when the test declares it", async ({ page, baseURL }) => {
    const origin = appOrigin(baseURL);
    const monitor = new PageMonitor(page, origin);
    await openApp(page);

    monitor.expectErrorResponse({ url: `${origin}${MISSING}`, status: 404 });
    // A declaration covers one status: the same URL answering 500 still fails.
    monitor.expectErrorResponse({ url: /\/__monitor-probe\/broken$/, status: 404 });
    await fetchFromPage(page, monitor, [MISSING, BROKEN]);

    expect(monitor.unexpectedErrorResponses()).toEqual([{ url: `${origin}${BROKEN}`, status: 500 }]);
    expect(() => monitor.expectNoErrorResponses()).toThrow(/status >= 400/);

    monitor.expectErrorResponse({ url: `${origin}${BROKEN}`, status: 500 });
    expect(() => monitor.expectNoErrorResponses()).not.toThrow();
  });

  test("watches the origin root when VITE_API_BASE_URL is unset (AC-G6)", async ({ page, baseURL }) => {
    const origin = appOrigin(baseURL);
    // The client's fallback: unset and empty both resolve to the origin root.
    expect(apiBaseUrl(origin, undefined)).toBe(`${origin}/`);
    expect(apiBaseUrl(origin, "")).toBe(`${origin}/`);
    expect(apiBaseUrl(origin, "/api")).toBe(`${origin}/api/`);
    expect(apiBaseUrl(origin, "https://api.example.test/v1/")).toBe("https://api.example.test/v1/");

    const monitor = new PageMonitor(page, origin, apiBaseUrl(origin, undefined));
    // The fallback this monitor used before: a request outside `/api/` slipped past it.
    const previousFallback = new PageMonitor(page, origin, `${origin}/api/`);
    await openApp(page);
    await monitor.idle();
    // The document, scripts, styles, and fonts share the origin root but are not API requests.
    expect(monitor.requests.length).toBeGreaterThan(0);
    expect(monitor.apiRequests()).toEqual([]);

    await fetchFromPage(page, monitor, [HEALTH]);

    expect(monitor.apiRequests()).toEqual([`${origin}${HEALTH}`]);
    expect(previousFallback.apiRequests()).toEqual([]);
  });
});
