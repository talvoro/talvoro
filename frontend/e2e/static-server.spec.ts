/**
 * Proves the E2E static server's rules (see `static-server.ts`): navigation paths get the SPA
 * shell, missing files get 404 with no shell body, and hostile paths never get the shell.
 */
import { expect, test } from "@playwright/test";

const SHELL_MARKER = /<!doctype html|<html/i;

test.describe("E2E static server", () => {
  test("a deep link to a client route gets the SPA shell with 200", async ({ request, page }) => {
    const home = await request.get("/");
    expect(home.status()).toBe(200);
    const shell = await home.text();
    expect(shell).toMatch(SHELL_MARKER);

    for (const path of ["/settings/team", "/jobs", "/no-such-page/at-all"]) {
      const response = await request.get(path);
      expect(response.status(), path).toBe(200);
      expect(response.headers()["content-type"], path).toContain("text/html");
      expect(await response.text(), path).toBe(shell);
    }

    // The browser renders the deep link as the client route, not as an error page.
    const navigation = await page.goto("/settings/team");
    expect(navigation?.status()).toBe(200);
    await expect(page.getByTestId("app-sidebar")).toBeVisible();
  });

  test("a missing path that looks like a file gets 404 without the shell", async ({ request }) => {
    for (const path of ["/assets/missing.js", "/assets/missing.css", "/favicon-missing.png", "/missing.html"]) {
      const response = await request.get(path, { headers: { Accept: "text/html,*/*" } });
      expect(response.status(), path).toBe(404);
      expect(await response.text(), path).not.toMatch(SHELL_MARKER);
    }
  });

  test("an existing asset is served as a file", async ({ request }) => {
    const shell = await (await request.get("/")).text();
    const script = shell.match(/href="(\/assets\/[^"]+\.js)"/)?.[1];
    expect(script, "the shell references a built script").toBeDefined();
    const response = await request.get(script ?? "");
    expect(response.status()).toBe(200);
    expect(response.headers()["content-type"]).toContain("text/javascript");
  });

  test("a path that escapes the build directory gets 404", async ({ request }) => {
    for (const path of ["/..%2F..%2Fpackage.json", "/assets/..%2F..%2F..%2Fpackage.json", "/..%2F..%2Fe2e"]) {
      const response = await request.get(path);
      expect(response.status(), path).toBe(404);
      expect(await response.text(), path).not.toMatch(SHELL_MARKER);
    }
  });

  test("a malformed percent-encoding gets 400 and the server keeps serving", async ({ request }) => {
    for (const path of ["/%E0%A4%A", "/assets/%ZZ.js", "/%"]) {
      const response = await request.get(path);
      expect(response.status(), path).toBe(400);
    }
    expect((await request.get("/")).status()).toBe(200);
  });

  test("a path the OpenAPI document lists is forwarded to the API", async ({ request }) => {
    const liveness = await request.get("/healthz");
    expect(liveness.status()).toBe(200);
    expect(liveness.headers()["content-type"]).toContain("application/json");
    expect(await liveness.json()).toEqual({ status: "ok" });

    // Only the documented paths: a near miss is still a client route and gets the SPA shell.
    for (const path of ["/healthz/extra", "/readyzz"]) {
      const response = await request.get(path);
      expect(response.status(), path).toBe(200);
      expect(await response.text(), path).toMatch(SHELL_MARKER);
    }
  });
});
