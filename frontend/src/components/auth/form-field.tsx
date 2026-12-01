import { type ComponentProps, useId } from "react";

import type { FieldError } from "react-hook-form";
import { useTranslation } from "react-i18next";

import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { isTranslationKey } from "@/lib/i18n";

import { isValidationKey } from "./auth-schemas";

type FormFieldProps = Omit<ComponentProps<"input">, "id"> & {
  /** Stable E2E handle: the input gets `field-<testId>`, its error `field-<testId>-error`. */
  testId: string;
  label: string;
  hint?: string;
  error?: FieldError;
};

/** A labelled input whose hint and translated error are linked by `aria-describedby` (AC-A2). */
export function FormField({ testId, label, hint, error, ...inputProps }: FormFieldProps) {
  const { t, i18n } = useTranslation();
  const id = useId();
  const hintId = `${id}-hint`;
  const errorId = `${id}-error`;
  const message = error?.message;
  // Only translation keys reach the UI: a form validation key, or a server error code's key
  // (`errors.fields.*`, see `server-errors.ts`). Anything else falls back to a generic hint.
  const errorText = error ? t(fieldErrorText(i18n, message)) : undefined;
  const describedBy = [hint ? hintId : null, errorText ? errorId : null].filter(Boolean).join(" ");

  return (
    <div className="flex flex-col gap-2">
      <Label htmlFor={id}>{label}</Label>
      <Input
        id={id}
        data-testid={`field-${testId}`}
        aria-invalid={errorText ? true : undefined}
        aria-describedby={describedBy || undefined}
        {...inputProps}
      />
      {hint ? (
        <p id={hintId} className="text-muted-foreground text-xs">
          {hint}
        </p>
      ) : null}
      {errorText ? (
        <p id={errorId} data-testid={`field-${testId}-error`} className="text-destructive text-xs font-medium">
          {errorText}
        </p>
      ) : null}
    </div>
  );
}

function fieldErrorText(instance: Parameters<typeof isTranslationKey>[0], message: string | undefined) {
  if (isValidationKey(message)) {
    return message;
  }
  if (message?.startsWith("errors.fields.") && isTranslationKey(instance, message)) {
    return message;
  }
  return "auth.validation.invalid";
}
