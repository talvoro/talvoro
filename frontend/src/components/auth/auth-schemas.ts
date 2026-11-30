import type { ParseKeys } from "i18next";
import { z } from "zod";

/** The minimum length of a new password. */
export const PASSWORD_MIN_LENGTH = 12;

/** Validation messages are translation keys; the form translates them when it renders (AC-A2). */
export const VALIDATION_KEYS = [
  "auth.validation.nameRequired",
  "auth.validation.emailRequired",
  "auth.validation.emailInvalid",
  "auth.validation.passwordRequired",
  "auth.validation.passwordTooShort",
] as const satisfies readonly ParseKeys[];

export type ValidationKey = (typeof VALIDATION_KEYS)[number];

export function isValidationKey(message: string | undefined): message is ValidationKey {
  return VALIDATION_KEYS.some((key) => key === message);
}

const email = z
  .string()
  .trim()
  .min(1, { error: "auth.validation.emailRequired" satisfies ValidationKey })
  .pipe(z.email({ error: "auth.validation.emailInvalid" satisfies ValidationKey }));

export const signInSchema = z.object({
  email,
  // A stored password is checked as typed: no trimming and no length rule at sign-in.
  password: z.string().min(1, { error: "auth.validation.passwordRequired" satisfies ValidationKey }),
});

export const signUpSchema = z.object({
  name: z
    .string()
    .trim()
    .min(1, { error: "auth.validation.nameRequired" satisfies ValidationKey }),
  email,
  password: z
    .string()
    .min(1, { error: "auth.validation.passwordRequired" satisfies ValidationKey })
    .min(PASSWORD_MIN_LENGTH, { error: "auth.validation.passwordTooShort" satisfies ValidationKey }),
});

export const forgotPasswordSchema = z.object({ email });

export type SignInValues = z.infer<typeof signInSchema>;
export type SignUpValues = z.infer<typeof signUpSchema>;
export type ForgotPasswordValues = z.infer<typeof forgotPasswordSchema>;
