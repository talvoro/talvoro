import { describe, expect, it } from "vitest";

import { PREFERENCES_BOOT_SCRIPT, resolveLocale, resolveTheme, STORAGE_KEYS } from "./preferences";
import { runInNewContext } from "node:vm";

type BootResult = { dark: boolean; colorScheme: string; lang: string };

/** Runs the inline boot script against a minimal fake document. */
function runBootScript(stored: Record<string, string>, prefersDark: boolean): BootResult {
  const classes = new Set<string>();
  const html = {
    lang: "en-US",
    style: { colorScheme: "" },
    classList: {
      toggle: (name: string, force: boolean) => (force ? classes.add(name) : classes.delete(name)),
    },
  };
  runInNewContext(PREFERENCES_BOOT_SCRIPT, {
    document: { documentElement: html },
    localStorage: { getItem: (key: string) => stored[key] ?? null },
    window: { matchMedia: () => ({ matches: prefersDark }) },
  });
  return { dark: classes.has("dark"), colorScheme: html.style.colorScheme, lang: html.lang };
}

describe("preferences", () => {
  it("never detects the browser language: a first visit is en-US (i18n rule 2)", () => {
    expect(resolveLocale(null)).toBe("en-US");
    expect(resolveLocale("fr-FR")).toBe("en-US");
    expect(resolveLocale("pt-BR")).toBe("pt-BR");
  });

  it("follows prefers-color-scheme on a first visit, then the stored choice (theming rule 3)", () => {
    expect(resolveTheme(null, true)).toBe("dark");
    expect(resolveTheme(null, false)).toBe("light");
    expect(resolveTheme("light", true)).toBe("light");
    expect(resolveTheme("sepia", true)).toBe("dark");
  });

  it("boot script applies the system theme on a first visit", () => {
    expect(runBootScript({}, true)).toEqual({ dark: true, colorScheme: "dark", lang: "en-US" });
    expect(runBootScript({}, false)).toEqual({ dark: false, colorScheme: "light", lang: "en-US" });
  });

  it("boot script applies the stored theme and locale before the first paint", () => {
    const stored = { [STORAGE_KEYS.theme]: "light", [STORAGE_KEYS.locale]: "pt-BR" };
    expect(runBootScript(stored, true)).toEqual({ dark: false, colorScheme: "light", lang: "pt-BR" });
  });

  it("boot script ignores unknown stored values", () => {
    const stored = { [STORAGE_KEYS.theme]: "neon", [STORAGE_KEYS.locale]: "xx-XX" };
    expect(runBootScript(stored, true)).toEqual({ dark: true, colorScheme: "dark", lang: "en-US" });
  });
});
