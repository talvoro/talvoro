import { expect, type Page } from "@playwright/test";

import { LEGACY_STRINGS } from "../fixtures/legacy-strings";
import { type AppLocale, bundleMatchers } from "./locale-bundles";

/** Collects console errors, page errors, and requests for the whole test (AC-G1, AC-G5, AC-G6). */
export class PageMonitor {
  readonly consoleErrors: string[] = [];
  readonly pageErrors: string[] = [];
  readonly requests: string[] = [];

  constructor(page: Page) {
    page.on("console", (message) => {
      if (message.type() === "error") {
        this.consoleErrors.push(message.text());
      }
    });
    page.on("pageerror", (error) => this.pageErrors.push(error.message));
    page.on("request", (request) => this.requests.push(request.url()));
  }

  foreignRequests(appOrigin: string): string[] {
    return this.requests.filter((url) => {
      const { origin, protocol } = new URL(url);
      return protocol !== "data:" && protocol !== "blob:" && origin !== appOrigin;
    });
  }

  apiRequests(apiBaseUrl: string): string[] {
    return this.requests.filter((url) => url.startsWith(apiBaseUrl));
  }
}

type PageStrings = { texts: string[]; attributes: string[]; title: string; meta: string[] };

/** Visible text nodes plus user-facing attributes, as rendered right now. */
export async function readPageStrings(page: Page): Promise<PageStrings> {
  return page.evaluate(() => {
    const texts: string[] = [];
    const walker = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT);
    for (let node = walker.nextNode(); node; node = walker.nextNode()) {
      const text = node.textContent?.trim() ?? "";
      const parent = node.parentElement;
      if (!text || !parent || parent.closest("script, style, noscript")) {
        continue;
      }
      if (parent.checkVisibility({ opacityProperty: true, visibilityProperty: true })) {
        texts.push(text);
      }
    }
    const attributes = [...document.body.querySelectorAll("[aria-label], [title], [placeholder], img[alt]")]
      .filter((element) => element.checkVisibility())
      .flatMap((element) =>
        ["aria-label", "title", "placeholder", "alt"].map((name) => element.getAttribute(name)?.trim() ?? ""),
      )
      .filter(Boolean);
    const meta = [...document.head.querySelectorAll("meta[content]")].map(
      (element) => element.getAttribute("content") ?? "",
    );
    return { texts, attributes, title: document.title, meta };
  });
}

const RAW_KEY = /^[a-z][a-zA-Z]*(?:\.[a-zA-Z0-9-]+)+$/;

/** AC-G2, AC-G3, AC-G4: no template strings, no raw keys, and every string from the active bundle. */
export async function expectLocalizedStrings(page: Page, locale: AppLocale): Promise<void> {
  const strings = await readPageStrings(page);
  const everything = [...strings.texts, ...strings.attributes, strings.title, ...strings.meta].join("\n").toLowerCase();

  const legacy = LEGACY_STRINGS.filter((entry) => everything.includes(entry.toLowerCase()));
  expect(legacy, "legacy template strings (AC-G2)").toEqual([]);

  const rawKeys = [...strings.texts, ...strings.attributes].filter((text) => RAW_KEY.test(text));
  expect(rawKeys, "raw i18n keys (AC-G3)").toEqual([]);

  const matchers = bundleMatchers(locale);
  const foreign = [...strings.texts, ...strings.attributes].filter(
    (text) => !matchers.some((matcher) => matcher.test(text)),
  );
  expect(foreign, `strings that are not in ${locale}.json (AC-G4)`).toEqual([]);
}

/**
 * Resolves once every finite CSS animation and transition in the document has finished, such as a
 * dialog's fade-in. `toBeVisible()` passes at the first frame, so an audit that reads opacity must
 * wait for this event first. Infinite animations (spinners) are left running.
 */
export async function animationsFinished(page: Page): Promise<void> {
  await page.evaluate(() =>
    Promise.all(
      document
        .getAnimations()
        .filter((animation) => animation.effect?.getComputedTiming().endTime !== Number.POSITIVE_INFINITY)
        .map((animation) => animation.finished.catch(() => undefined)),
    ).then(() => undefined),
  );
}

export type ContrastFailure = { text: string; ratio: number; required: number; color: string; background: string };

/**
 * WCAG 2.1 AA contrast audit (AC-G7): 4.5:1 for body text, 3:1 for large text and for icons.
 * Colors are resolved by painting them on a canvas, so any CSS color syntax and every
 * semi-transparent background layer are composited exactly as the browser does.
 */
export async function findContrastFailures(page: Page): Promise<ContrastFailure[]> {
  return page.evaluate(() => {
    const canvas = document.createElement("canvas");
    canvas.width = 1;
    canvas.height = 1;
    const context = canvas.getContext("2d", { willReadFrequently: true });
    if (!context) {
      throw new Error("No 2D canvas context");
    }

    const pixel = (): [number, number, number] => {
      const [r = 0, g = 0, b = 0] = context.getImageData(0, 0, 1, 1).data;
      return [r, g, b];
    };

    const luminance = ([r, g, b]: [number, number, number]): number => {
      const channel = (value: number) => {
        const s = value / 255;
        return s <= 0.03928 ? s / 12.92 : ((s + 0.055) / 1.055) ** 2.4;
      };
      return 0.2126 * channel(r) + 0.7152 * channel(g) + 0.0722 * channel(b);
    };

    const ancestry = (element: Element): Element[] => {
      const chain: Element[] = [];
      for (let current: Element | null = element; current; current = current.parentElement) {
        chain.unshift(current);
      }
      return chain;
    };

    const measure = (element: Element, required: number, text: string) => {
      context.globalAlpha = 1;
      context.fillStyle = "#ffffff";
      context.fillRect(0, 0, 1, 1);
      let opacity = 1;
      for (const layer of ancestry(element)) {
        const style = getComputedStyle(layer);
        opacity *= Number(style.opacity);
        context.globalAlpha = 1;
        context.fillStyle = style.backgroundColor;
        context.fillRect(0, 0, 1, 1);
      }
      const background = pixel();
      const color = getComputedStyle(element).color;
      context.globalAlpha = opacity;
      context.fillStyle = color;
      context.fillRect(0, 0, 1, 1);
      const foreground = pixel();
      const [lighter, darker] = [luminance(background), luminance(foreground)].sort((a, b) => b - a) as [
        number,
        number,
      ];
      const ratio = (lighter + 0.05) / (darker + 0.05);
      return ratio + 0.005 < required
        ? [{ text, ratio: Math.round(ratio * 100) / 100, required, color, background: `rgb(${background.join(" ")})` }]
        : [];
    };

    const isVisible = (element: Element) =>
      element.checkVisibility({ opacityProperty: true, visibilityProperty: true });

    const textFailures = [...document.body.querySelectorAll("*")].flatMap((element) => {
      const text = [...element.childNodes]
        .filter((node) => node.nodeType === Node.TEXT_NODE)
        .map((node) => node.textContent?.trim() ?? "")
        .join(" ")
        .trim();
      if (!text || element.closest("script, style, noscript, svg") || !isVisible(element)) {
        return [];
      }
      const style = getComputedStyle(element);
      const size = Number.parseFloat(style.fontSize);
      const large = size >= 24 || (size >= 18.66 && Number(style.fontWeight) >= 700);
      return measure(element, large ? 3 : 4.5, text);
    });

    const iconFailures = [...document.body.querySelectorAll("svg")]
      .filter((icon) => isVisible(icon))
      .flatMap((icon) =>
        measure(icon, 3, `icon in ${icon.parentElement?.getAttribute("data-testid") ?? icon.parentElement?.tagName}`),
      );

    return [...textFailures, ...iconFailures];
  });
}

/** True when the focused element shows a ring or outline painted in `--ring`. */
export async function focusRingUsesRingToken(page: Page): Promise<boolean> {
  return page.evaluate(() => {
    const element = document.activeElement;
    if (!element || element === document.body) {
      return false;
    }
    const style = getComputedStyle(element);
    const ring = getComputedStyle(document.documentElement).getPropertyValue("--ring").trim();
    const candidates = [
      style.outlineStyle !== "none" && Number.parseFloat(style.outlineWidth) > 0 ? style.outlineColor : "",
      ...(style.boxShadow === "none"
        ? []
        : (style.boxShadow.match(/(?:rgba?|color|oklab|oklch|lab|lch)\([^)]*\)/g) ?? [])),
    ].filter(Boolean);

    const canvas = document.createElement("canvas");
    canvas.width = 1;
    canvas.height = 1;
    const context = canvas.getContext("2d", { willReadFrequently: true });
    if (!context) {
      return false;
    }
    const rgb = (color: string): number[] => {
      context.clearRect(0, 0, 1, 1);
      context.fillStyle = color;
      context.fillRect(0, 0, 1, 1);
      const [r = 0, g = 0, b = 0, a = 0] = context.getImageData(0, 0, 1, 1).data;
      return a === 0 ? [] : [r, g, b];
    };
    const expected = rgb(ring);
    return candidates.some((candidate) => {
      const actual = rgb(candidate);
      return (
        actual.length === 3 && actual.every((channel, index) => Math.abs(channel - (expected[index] ?? -999)) <= 3)
      );
    });
  });
}
