/**
 * Server validation errors as translated messages (multi-tenant workspaces spec §4). Each item of a
 * `422 validation-failed` answer has a JSON Pointer and, usually, a stable `code` such as
 * `password.too_short`. The message to show is the bundle key `errors.fields.<code>`; a code the
 * bundles do not know yet, or an item without a code, falls back to a generic message, so a newer
 * API never shows a raw key or its `en-US` text.
 */
import type { ParseKeys } from "i18next";

import type { ApiError } from "./api-client";
import { VALIDATION_FAILED_TYPE } from "./business-units";
import { type i18n as I18n, isTranslationKey } from "./i18n";

/** The message for a validation error the bundles have no text for. */
export const FALLBACK_FIELD_ERROR_KEY = "errors.fields.invalid" satisfies ParseKeys;

/** The bundle key for a server error code, or the fallback. */
export function fieldErrorKey(instance: Pick<typeof I18n, "exists" | "t">, code: string | undefined): ParseKeys {
  const key = `errors.fields.${code ?? ""}`;
  return code && isTranslationKey(instance, key) ? key : FALLBACK_FIELD_ERROR_KEY;
}

/** One server validation error on a form field. */
export type ServerFieldError<Field extends string> = { field: Field; code: string | undefined };

/**
 * The errors of a `422 validation-failed` answer that point at one of `fields` (pointer `/password`
 * is the `password` field). `aliases` maps other pointers to a field, such as `/new_password` to the
 * form's `password`. Errors on anything else are left out; the form shows a general message.
 */
export function serverFieldErrors<Field extends string>(
  error: ApiError,
  fields: readonly Field[],
  aliases: Readonly<Record<string, Field>> = {},
): ServerFieldError<Field>[] {
  if (error.type !== VALIDATION_FAILED_TYPE) {
    return [];
  }
  return (error.errors ?? []).flatMap(({ pointer, code }) => {
    const field = fields.find((name) => pointer === `/${name}`) ?? aliases[pointer];
    return field ? [{ field, code }] : [];
  });
}

/**
 * Every server error code of a `422 validation-failed` answer, including those that point inside a
 * list (`/memberships/0/role`) rather than at one form field.
 */
export function serverErrorCodes(error: ApiError): (string | undefined)[] {
  return error.type === VALIDATION_FAILED_TYPE ? (error.errors ?? []).map(({ code }) => code) : [];
}
