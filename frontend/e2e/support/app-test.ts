import { test as base, expect, type Page } from "@playwright/test";

import { animationsFinished, expectLocalizedStrings, findContrastFailures, PageMonitor } from "./audits";
import { type AppLocale, translate } from "./locale-bundles";

export type AppTheme = "light" | "dark";

/** The app shell (sidebar and header) or the minimal auth layout of `/auth/*`. */
export type AppLayout = "app" | "auth";

export type AppOptions = {
  appLocale: AppLocale;
  appTheme: AppTheme;
};

type AppFixtures = {
  monitor: PageMonitor;
  app: AppDriver;
};

export class AppDriver {
  /** The layout the last `open` waited for. */
  private layout: AppLayout = "app";

  constructor(
    readonly page: Page,
    readonly locale: AppLocale,
    readonly theme: AppTheme,
    readonly monitor: PageMonitor,
  ) {}

  t(key: string, values?: Record<string, string>): string {
    return translate(this.locale, key, values);
  }

  /**
   * Opens a path on a first visit. The theme comes from `prefers-color-scheme` (the project's
   * color scheme); `pt-BR` is chosen through the locale switcher, as a user would.
   */
  async open(path: string, { layout = "app" }: { layout?: AppLayout } = {}): Promise<void> {
    this.layout = layout;
    await this.page.goto(path);
    await expect(this.page.getByTestId(layout === "app" ? "app-sidebar" : "auth-layout")).toBeVisible();
    await this.expectTheme(this.theme);
    if (this.locale !== "en-US") {
      await this.switchLocale(this.locale);
    }
    await expect(this.page.locator("html")).toHaveAttribute("lang", this.locale);
  }

  async expectTheme(theme: AppTheme): Promise<void> {
    const html = this.page.locator("html");
    if (theme === "dark") {
      await expect(html).toHaveClass(/\bdark\b/);
    } else {
      await expect(html).not.toHaveClass(/\bdark\b/);
    }
  }

  async switchLocale(locale: AppLocale): Promise<void> {
    const menu = this.page.getByTestId("locale-menu");
    await this.page.getByTestId("locale-switcher").click();
    await expect(menu).toBeVisible();
    await this.page.getByTestId(`locale-option-${locale}`).click();
    await expect(this.page.locator("html")).toHaveAttribute("lang", locale);
    await expect(menu).toBeHidden();
  }

  /** AC-G1 to AC-G8 for the page as it is rendered now. */
  async expectGlobalCriteria(pageHeadingKey: string): Promise<void> {
    const { page, monitor } = this;
    // Fonts and images finish loading, and every request has its response, before the request,
    // status, and contrast audits.
    await page.evaluate(() =>
      Promise.all([
        document.fonts.ready,
        ...[...document.images].map((image) => image.decode().catch(() => undefined)),
      ]).then(() => undefined),
    );
    await monitor.idle();

    expect(monitor.consoleErrors, "console errors (AC-G1)").toEqual([]);
    expect(monitor.pageErrors, "uncaught page errors (AC-G1)").toEqual([]);
    monitor.expectNoErrorResponses();
    await expectLocalizedStrings(page, this.locale);
    expect(monitor.foreignRequests(), "third-party requests (AC-G5)").toEqual([]);
    // AC-G6: the auth layout calls no API at all (D2). The app shell's one API call is its
    // readiness probe, `GET /readyz` through the generated client (shared core spec S7, AC 5).
    const allowedApiRequests = this.layout === "app" ? [monitor.readinessUrl()] : [];
    expect(
      monitor.apiRequests().filter((url) => !allowedApiRequests.includes(url)),
      "API requests (AC-G6)",
    ).toEqual([]);
    // Contrast multiplies in ancestor opacity, so an element that is still fading in must settle first.
    await animationsFinished(page);
    expect(await findContrastFailures(page), `contrast in ${this.theme} mode (AC-G7)`).toEqual([]);
    await expect(page).toHaveTitle(this.t("common.titleTemplate", { page: this.t(pageHeadingKey) }));
    await expect(page.locator("html")).toHaveAttribute("lang", this.locale);
  }
}

export const test = base.extend<AppOptions & AppFixtures>({
  appLocale: ["en-US", { option: true }],
  appTheme: ["light", { option: true }],
  monitor: async ({ page, baseURL }, use, testInfo) => {
    if (!baseURL) {
      throw new Error("The Playwright config must set `use.baseURL`.");
    }
    const monitor = new PageMonitor(page, new URL(baseURL).origin);
    await use(monitor);
    // Every test, not only those that run the global audit, fails on an undeclared error response.
    if (testInfo.status === testInfo.expectedStatus) {
      await monitor.idle();
      monitor.expectNoErrorResponses();
    }
  },
  app: async ({ page, appLocale, appTheme, monitor }, use) => {
    await use(new AppDriver(page, appLocale, appTheme, monitor));
  },
});

export { expect };
