import { defineConfig, devices } from "@playwright/test";

import type { AppOptions } from "./e2e/support/app-test";

const port = Number(process.env.WEB_PORT ?? 4173);
const baseURL = process.env.PLAYWRIGHT_BASE_URL ?? `http://127.0.0.1:${port}`;
const apiPort = Number(process.env.API_PORT ?? 8080);
const apiOrigin = `http://127.0.0.1:${apiPort}`;

// The app shell asks the API's `/readyz` on every load, so the scenarios run against a real API on a
// dedicated test database. The API applies its migrations on start.
if (!process.env.DATABASE_URL) {
  throw new Error("E2E needs DATABASE_URL: a dedicated test database for the API the app shell calls.");
}

const locales = ["en-US", "pt-BR"] as const;
const themes = ["light", "dark"] as const;

/** Every scenario runs in four combinations: en-US/pt-BR × Light/Dark (spec section 5). */
export default defineConfig<AppOptions>({
  testDir: "./e2e",
  forbidOnly: true,
  fullyParallel: true,
  retries: 0,
  reporter: [["list"], ["html", { open: "never" }]],
  use: {
    baseURL,
    video: "on",
    trace: "retain-on-failure",
    // The app never detects the browser language; a fixed browser locale keeps `Intl` deterministic.
    locale: "en-US",
    timezoneId: "UTC",
  },
  projects: locales.flatMap((appLocale) =>
    themes.map((appTheme) => ({
      name: `${appLocale}-${appTheme}`,
      use: { ...devices["Desktop Chrome"], colorScheme: appTheme, appLocale, appTheme },
    })),
  ),
  webServer: [
    {
      // The Community Edition API, built from this checkout. The first run compiles it.
      command: "cargo run --locked --quiet -p ats-api --no-default-features",
      cwd: "..",
      env: { TALVORO_LISTEN_ADDR: `127.0.0.1:${apiPort}` },
      url: `${apiOrigin}/healthz`,
      timeout: 15 * 60_000,
      reuseExistingServer: false,
      stdout: "pipe",
    },
    {
      // Serves the built static files, so `pnpm --dir frontend build` must run first. The API's
      // documented paths are forwarded to the API, as a same-origin deployment does.
      command: `node e2e/static-server.ts --port ${port} --host 127.0.0.1 --api-origin ${apiOrigin}`,
      url: baseURL,
      reuseExistingServer: false,
      stdout: "pipe",
    },
  ],
});
