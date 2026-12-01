import { describe, expect, it } from "vitest";

import { ApiError } from "./api-client";
import { VALIDATION_FAILED_TYPE } from "./business-units";
import { createI18n } from "./i18n";
import { FALLBACK_FIELD_ERROR_KEY, fieldErrorKey, serverErrorCodes, serverFieldErrors } from "./server-errors";

const i18n = createI18n("en-US");

function validationFailed(errors: { pointer: string; message: string; code?: string }[]): ApiError {
  return new ApiError({ type: VALIDATION_FAILED_TYPE, title: "Validation Failed", status: 422, errors });
}

describe("server validation errors (spec §4)", () => {
  it("translate every code the Team and account APIs document", () => {
    for (const code of [
      "email.invalid",
      "display_name.invalid_length",
      "display_name.control_characters",
      "password.too_short",
      "password.too_long",
      "password.equals_email",
      "new_password.too_short",
      "new_password.too_long",
      "new_password.equals_email",
      "memberships.not_member",
      "memberships.duplicate_unit",
      "memberships.archived_unit",
      "memberships.client_reviewer_not_external",
    ]) {
      expect(fieldErrorKey(i18n, code), code).toBe(`errors.fields.${code}`);
    }
  });

  it("fall back to a generic message for an unknown code or none", () => {
    expect(fieldErrorKey(i18n, "password.too_fancy")).toBe(FALLBACK_FIELD_ERROR_KEY);
    expect(fieldErrorKey(i18n, "password")).toBe(FALLBACK_FIELD_ERROR_KEY);
    expect(fieldErrorKey(i18n, undefined)).toBe(FALLBACK_FIELD_ERROR_KEY);
    expect(i18n.t(FALLBACK_FIELD_ERROR_KEY)).toBe("Check this field.");
  });

  it("map pointers to form fields, aliases included, and leave the rest to a general message", () => {
    const error = validationFailed([
      { pointer: "/new_password", message: "Too short", code: "new_password.too_short" },
      { pointer: "/display_name", message: "Bad", code: "display_name.invalid_length" },
      { pointer: "/memberships/0/role", message: "No", code: "memberships.not_member" },
    ]);
    expect(serverFieldErrors(error, ["password"], { "/new_password": "password" })).toEqual([
      { field: "password", code: "new_password.too_short" },
    ]);
    expect(serverFieldErrors(error, ["display_name"])).toEqual([
      { field: "display_name", code: "display_name.invalid_length" },
    ]);
    expect(serverErrorCodes(error)).toEqual([
      "new_password.too_short",
      "display_name.invalid_length",
      "memberships.not_member",
    ]);
  });

  it("ignore other problems", () => {
    const conflict = new ApiError({ type: "urn:talvoro:problem:conflict", title: "Conflict", status: 409 });
    expect(serverFieldErrors(conflict, ["email"])).toEqual([]);
    expect(serverErrorCodes(conflict)).toEqual([]);
  });
});
