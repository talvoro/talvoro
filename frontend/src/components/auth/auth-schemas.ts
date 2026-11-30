import type { ParseKeys } from "i18next";
import { z } from "zod";

/** Validation messages are translation keys; the form translates them when it renders (AC-A2). */
export const VALIDATION_KEYS = [
  "auth.validation.organizationRequired",
  "auth.validation.emailRequired",
  "auth.validation.emailInvalid",
  "auth.validation.passwordRequired",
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
  // The organization's slug as the user types it; the API matches it. Any mismatch is the same
  // "incorrect" error as a wrong password, so the form checks presence only.
  organization: z
    .string()
    .trim()
    .min(1, { error: "auth.validation.organizationRequired" satisfies ValidationKey }),
  email,
  // A stored password is checked as typed: no trimming and no length rule at sign-in.
  password: z.string().min(1, { error: "auth.validation.passwordRequired" satisfies ValidationKey }),
});

export const forgotPasswordSchema = z.object({ email });

export type SignInValues = z.infer<typeof signInSchema>;
export type ForgotPasswordValues = z.infer<typeof forgotPasswordSchema>;
