import { describe, expect, it } from "vitest";
import type { z } from "zod";

import enUS from "@/locales/en-US.json";

import {
  acceptInvitationSchema,
  forgotPasswordSchema,
  isValidationKey,
  resetPasswordSchema,
  signInSchema,
  VALIDATION_KEYS,
} from "./auth-schemas";

/** The first message for each field, as the form shows it. */
function fieldErrors(schema: z.ZodType, values: unknown): Record<string, string> {
  const result = schema.safeParse(values);
  if (result.success) {
    return {};
  }
  const errors: Record<string, string> = {};
  for (const issue of result.error.issues) {
    const field = String(issue.path[0]);
    errors[field] ??= issue.message;
  }
  return errors;
}

describe("auth form schemas", () => {
  it("use only validation keys that exist in the en-US bundle", () => {
    const validation = enUS.auth.validation as Record<string, string>;
    for (const key of VALIDATION_KEYS) {
      expect(validation[key.replace("auth.validation.", "")], key).toBeTypeOf("string");
    }
    expect(isValidationKey("auth.validation.emailInvalid")).toBe(true);
    expect(isValidationKey("Invalid input")).toBe(false);
    expect(isValidationKey(undefined)).toBe(false);
  });

  it("require every sign-in field", () => {
    expect(fieldErrors(signInSchema, { organization: " ", email: "", password: "" })).toEqual({
      organization: "auth.validation.organizationRequired",
      email: "auth.validation.emailRequired",
      password: "auth.validation.passwordRequired",
    });
  });

  it("reject an invalid email, and treat a blank one as missing", () => {
    expect(fieldErrors(forgotPasswordSchema, { organization: "acme", email: "not-an-email" })).toEqual({
      email: "auth.validation.emailInvalid",
    });
    expect(fieldErrors(forgotPasswordSchema, { organization: "acme", email: "   " })).toEqual({
      email: "auth.validation.emailRequired",
    });
  });

  it("ask for the organization and the email to reset a password (spec §7.4)", () => {
    expect(fieldErrors(forgotPasswordSchema, { organization: " ", email: "" })).toEqual({
      organization: "auth.validation.organizationRequired",
      email: "auth.validation.emailRequired",
    });
  });

  it("take a new password of 12 to 128 Unicode characters, never trimmed (spec §7.3)", () => {
    expect(fieldErrors(resetPasswordSchema, { password: "" })).toEqual({
      password: "auth.validation.passwordRequired",
    });
    expect(fieldErrors(resetPasswordSchema, { password: "short pass" })).toEqual({
      password: "auth.validation.passwordTooShort",
    });
    expect(fieldErrors(resetPasswordSchema, { password: "x".repeat(129) })).toEqual({
      password: "auth.validation.passwordTooLong",
    });
    // Twelve characters, counted as characters rather than UTF-16 code units.
    expect(resetPasswordSchema.safeParse({ password: "\u{1F511}".repeat(12) }).success).toBe(true);
    expect(fieldErrors(resetPasswordSchema, { password: "\u{1F511}".repeat(6) })).toEqual({
      password: "auth.validation.passwordTooShort",
    });
    expect(resetPasswordSchema.parse({ password: "  twelve chars  " })).toEqual({ password: "  twelve chars  " });
  });

  it("take a display name of 1 to 120 characters and a new password to accept an invitation", () => {
    expect(fieldErrors(acceptInvitationSchema, { displayName: "  ", password: "" })).toEqual({
      displayName: "auth.validation.displayNameRequired",
      password: "auth.validation.passwordRequired",
    });
    expect(fieldErrors(acceptInvitationSchema, { displayName: "a".repeat(121), password: "long enough pass" })).toEqual(
      { displayName: "auth.validation.displayNameTooLong" },
    );
    expect(acceptInvitationSchema.parse({ displayName: " Ana ", password: "long enough pass" })).toEqual({
      displayName: "Ana",
      password: "long enough pass",
    });
  });

  it("accept valid values and trim the organization and the email, never the password", () => {
    expect(signInSchema.parse({ organization: " acme ", email: " ada@example.com ", password: " pass " })).toEqual({
      organization: "acme",
      email: "ada@example.com",
      password: " pass ",
    });
    expect(forgotPasswordSchema.parse({ organization: " acme ", email: " ada@example.com " })).toEqual({
      organization: "acme",
      email: "ada@example.com",
    });
  });
});
