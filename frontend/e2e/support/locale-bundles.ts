import enUS from "../../src/locales/en-US.json" with { type: "json" };
import ptBR from "../../src/locales/pt-BR.json" with { type: "json" };

export type AppLocale = "en-US" | "pt-BR";

export const BUNDLES: Record<AppLocale, unknown> = { "en-US": enUS, "pt-BR": ptBR };

export function flattenBundle(value: unknown, prefix = ""): Map<string, string> {
  const entries = new Map<string, string>();
  if (typeof value === "string") {
    entries.set(prefix, value);
  } else if (value && typeof value === "object") {
    for (const [key, child] of Object.entries(value)) {
      for (const [path, text] of flattenBundle(child, prefix ? `${prefix}.${key}` : key)) {
        entries.set(path, text);
      }
    }
  }
  return entries;
}

export function translate(locale: AppLocale, key: string, values: Record<string, string> = {}): string {
  const template = flattenBundle(BUNDLES[locale]).get(key);
  if (template === undefined) {
    throw new Error(`Unknown key ${key}`);
  }
  return template.replace(/\{\{(\w+)\}\}/g, (_, name: string) => values[name] ?? `{{${name}}}`);
}

function escapeRegExp(text: string): string {
  return text.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
}

/** Matchers for every string of a bundle; `{{name}}` placeholders match any text. */
export function bundleMatchers(locale: AppLocale): RegExp[] {
  return [...flattenBundle(BUNDLES[locale]).values()].map(
    (text) => new RegExp(`^${escapeRegExp(text).replace(/\\\{\\\{\w+\\\}\\\}/g, ".+")}$`, "s"),
  );
}
