/**
 * Keys whose `pt-BR` value may equal the `en-US` value (i18n rule 6).
 * Keep this list short: brand names, the title template, and locale endonyms only.
 */
export const IDENTICAL_TRANSLATION_ALLOWLIST: readonly string[] = [
  "common.appName",
  "common.titleTemplate",
  "locale.en-US",
  "locale.pt-BR",
];
