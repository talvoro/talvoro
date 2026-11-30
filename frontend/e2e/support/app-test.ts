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
    const appOrigin = new URL(page.url()).origin;
    // Fonts and images finish loading before the request and contrast audits.
    await page.evaluate(() => document.fonts.ready.then(() => undefined));
    await page.waitForLoadState("networkidle");

    expect(monitor.consoleErrors, "console errors (AC-G1)").toEqual([]);
    expect(monitor.pageErrors, "uncaught page errors (AC-G1)").toEqual([]);
    await expectLocalizedStrings(page, this.locale);
    expect(monitor.foreignRequests(appOrigin), "third-party requests (AC-G5)").toEqual([]);
    const apiBaseUrl = process.env.VITE_API_BASE_URL ?? `${appOrigin}/api/`;
    expect(monitor.apiRequests(apiBaseUrl), "API requests (AC-G6)").toEqual([]);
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
  monitor: async ({ page }, use) => {
    await use(new PageMonitor(page));
  },
  app: async ({ page, appLocale, appTheme, monitor }, use) => {
    await use(new AppDriver(page, appLocale, appTheme, monitor));
  },
});

export { expect };
