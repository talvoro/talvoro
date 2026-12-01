import { describe, expect, it } from "vitest";

import { ApiError } from "./api-client";
import { serverFieldErrors, VALIDATION_FAILED_TYPE } from "./business-units";

describe("serverFieldErrors", () => {
  it("maps the pointers of a validation-failed answer to form fields, with their codes", () => {
    const error = new ApiError({
      type: VALIDATION_FAILED_TYPE,
      title: "Validation Failed",
      status: 422,
      errors: [
        { pointer: "/tax_id", code: "tax_id.invalid_checksum", message: "Wrong check digits." },
        { pointer: "/currency_code", message: "Unknown." },
        { pointer: "/branding_config/accent_color", code: "branding_config.accent_color.invalid_format", message: "" },
        { pointer: "", message: "The body is invalid." },
      ],
    });
    expect(serverFieldErrors(error)).toEqual([
      { field: "tax_id", code: "tax_id.invalid_checksum" },
      { field: "currency_code", code: undefined },
    ]);
  });

  it("finds no field errors in other problems", () => {
    const conflict = new ApiError({ type: "urn:talvoro:problem:conflict", title: "Conflict", status: 409 });
    expect(serverFieldErrors(conflict)).toEqual([]);
  });
});
