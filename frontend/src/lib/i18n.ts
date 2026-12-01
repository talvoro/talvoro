import i18next, { type ParseKeys } from "i18next";
import { initReactI18next } from "react-i18next";

import enUS from "@/locales/en-US.json";
import ptBR from "@/locales/pt-BR.json";

import {
  DEFAULT_LOCALE,
  LOCALES,
  type Locale,
  readPreference,
  resolveLocale,
  STORAGE_KEYS,
  writePreference,
} from "./preferences";

export const resources = {
  "en-US": { translation: enUS },
  "pt-BR": { translation: ptBR },
} as const satisfies Record<Locale, { translation: unknown }>;

/** Logs every missing key so the E2E console audit (AC-G1) catches it. */
export function reportMissingKey(languages: readonly string[], key: string): void {
  console.error(`Missing i18n key "${key}" for ${languages.join(", ")}`);
}

export function createI18n(initialLocale: Locale) {
  const instance = i18next.createInstance();
  void instance.use(initReactI18next).init({
    resources,
    lng: initialLocale,
    fallbackLng: DEFAULT_LOCALE,
    supportedLngs: [...LOCALES],
    load: "currentOnly",
    initAsync: false,
    interpolation: { escapeValue: false },
    returnNull: false,
    saveMissing: true,
    missingKeyHandler: (languages, _namespace, key) => reportMissingKey(languages, key),
  });
  return instance;
}

export const i18n = createI18n(resolveLocale(readPreference(STORAGE_KEYS.locale)));

i18n.on("languageChanged", (language) => {
  if (typeof document !== "undefined") {
    document.documentElement.lang = language;
  }
  writePreference(STORAGE_KEYS.locale, language);
});

/**
 * Whether `key` names a string of the active bundles, so a key built from API data (a permission
 * ID, an error code, a country code) can be passed to `t` without a cast. Unknown keys are checked
 * here instead of being reported as missing.
 */
export function isTranslationKey(instance: Pick<typeof i18n, "exists" | "t">, key: string): key is ParseKeys {
  return instance.exists(key) && typeof instance.t(key as ParseKeys, { returnObjects: true }) === "string";
}
