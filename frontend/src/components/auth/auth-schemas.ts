import type { ParseKeys } from "i18next";
import { z } from "zod";

/** Validation messages are translation keys; the form translates them when it renders (AC-A2). */
export const VALIDATION_KEYS = [
  "auth.validation.organizationRequired",
  "auth.validation.emailRequired",
  "auth.validation.emailInvalid",
  "auth.validation.passwordRequired",
  "auth.validation.passwordTooShort",
  "auth.validation.passwordTooLong",
  "auth.validation.displayNameRequired",
  "auth.validation.displayNameTooLong",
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

const organization = z
  .string()
  .trim()
  .min(1, { error: "auth.validation.organizationRequired" satisfies ValidationKey });

/** Passwords: 12 to 128 Unicode characters, never trimmed (spec §7.3). The API also refuses the email itself. */
export const PASSWORD_MIN_LENGTH = 12;
export const PASSWORD_MAX_LENGTH = 128;

const newPassword = z
  .string()
  .refine((value) => value.length > 0, {
    error: "auth.validation.passwordRequired" satisfies ValidationKey,
    abort: true,
  })
  .refine((value) => [...value].length >= PASSWORD_MIN_LENGTH, {
    error: "auth.validation.passwordTooShort" satisfies ValidationKey,
    abort: true,
  })
  .refine((value) => [...value].length <= PASSWORD_MAX_LENGTH, {
    error: "auth.validation.passwordTooLong" satisfies ValidationKey,
  });

export const signInSchema = z.object({
  // The organization's slug as the user types it; the API matches it. Any mismatch is the same
  // "incorrect" error as a wrong password, so the form checks presence only.
  organization,
  email,
  // A stored password is checked as typed: no trimming and no length rule at sign-in.
  password: z.string().min(1, { error: "auth.validation.passwordRequired" satisfies ValidationKey }),
});

/** Organization and email: the API answers the same whether or not the account exists (spec §7.4). */
export const forgotPasswordSchema = z.object({ organization, email });

/** A new password set with a reset link. */
export const resetPasswordSchema = z.object({ password: newPassword });

/** Accepting an invitation: the person's display name and their first password. */
export const acceptInvitationSchema = z.object({
  displayName: z
    .string()
    .trim()
    .min(1, { error: "auth.validation.displayNameRequired" satisfies ValidationKey })
    .max(120, { error: "auth.validation.displayNameTooLong" satisfies ValidationKey }),
  password: newPassword,
});

export type SignInValues = z.infer<typeof signInSchema>;
export type ForgotPasswordValues = z.infer<typeof forgotPasswordSchema>;
export type ResetPasswordValues = z.infer<typeof resetPasswordSchema>;
export type AcceptInvitationValues = z.infer<typeof acceptInvitationSchema>;

/** The privacy portal's magic link request: the email only; the organization is in the address (spec §7.3). */
export const portalLinkSchema = z.object({ email });

export type PortalLinkValues = z.infer<typeof portalLinkSchema>;
