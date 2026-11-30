import { type ComponentProps, useId } from "react";

import type { FieldError } from "react-hook-form";
import { useTranslation } from "react-i18next";

import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";

import { isValidationKey, PASSWORD_MIN_LENGTH } from "./auth-schemas";

type FormFieldProps = Omit<ComponentProps<"input">, "id"> & {
  /** Stable E2E handle: the input gets `field-<testId>`, its error `field-<testId>-error`. */
  testId: string;
  label: string;
  hint?: string;
  error?: FieldError;
};

/** A labelled input whose hint and translated error are linked by `aria-describedby` (AC-A2). */
export function FormField({ testId, label, hint, error, ...inputProps }: FormFieldProps) {
  const { t } = useTranslation();
  const id = useId();
  const hintId = `${id}-hint`;
  const errorId = `${id}-error`;
  const message = error?.message;
  // Only translation keys reach the UI; an unknown message falls back to a generic hint.
  const errorText = error
    ? isValidationKey(message)
      ? t(message, { min: PASSWORD_MIN_LENGTH })
      : t("auth.validation.invalid")
    : undefined;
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
