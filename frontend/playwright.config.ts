import { defineConfig, devices } from "@playwright/test";

import type { AppOptions } from "./e2e/support/app-test";

const port = Number(process.env.WEB_PORT ?? 4173);
const baseURL = process.env.PLAYWRIGHT_BASE_URL ?? `http://127.0.0.1:${port}`;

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
  // Serves the built static files, so `pnpm --dir frontend build` must run first.
  webServer: {
    command: `node e2e/static-server.ts --port ${port} --host 127.0.0.1`,
    url: baseURL,
    reuseExistingServer: false,
    stdout: "pipe",
  },
});
