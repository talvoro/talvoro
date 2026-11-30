import { describe, expect, it } from "vitest";
import type { z } from "zod";

import enUS from "@/locales/en-US.json";

import {
  forgotPasswordSchema,
  isValidationKey,
  PASSWORD_MIN_LENGTH,
  signInSchema,
  signUpSchema,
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

const VALID_PASSWORD = "a".repeat(PASSWORD_MIN_LENGTH);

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
    expect(fieldErrors(signInSchema, { email: "", password: "" })).toEqual({
      email: "auth.validation.emailRequired",
      password: "auth.validation.passwordRequired",
    });
  });

  it("reject an invalid email, and treat a blank one as missing", () => {
    expect(fieldErrors(forgotPasswordSchema, { email: "not-an-email" })).toEqual({
      email: "auth.validation.emailInvalid",
    });
    expect(fieldErrors(forgotPasswordSchema, { email: "   " })).toEqual({ email: "auth.validation.emailRequired" });
  });

  it("accept valid values and trim the email", () => {
    expect(signInSchema.parse({ email: " ada@example.com ", password: " pass " })).toEqual({
      email: "ada@example.com",
      password: " pass ",
    });
    expect(forgotPasswordSchema.safeParse({ email: "ada@example.com" }).success).toBe(true);
  });

  it("require a sign-up name and a long enough password", () => {
    expect(fieldErrors(signUpSchema, { name: " ", email: "ada@example.com", password: "short" })).toEqual({
      name: "auth.validation.nameRequired",
      password: "auth.validation.passwordTooShort",
    });
    expect(fieldErrors(signUpSchema, { name: "Ada", email: "ada@example.com", password: "" })).toEqual({
      password: "auth.validation.passwordRequired",
    });
    expect(
      signUpSchema.safeParse({ name: "Ada", email: "ada@example.com", password: VALID_PASSWORD.slice(1) }).success,
    ).toBe(false);
    expect(signUpSchema.safeParse({ name: "Ada", email: "ada@example.com", password: VALID_PASSWORD }).success).toBe(
      true,
    );
  });
});
