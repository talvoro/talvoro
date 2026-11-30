import { useTranslation } from "react-i18next";

import { Button } from "@/components/ui/button";

import { AuthCard, NotAvailableNotice } from "./auth-card";
import { AuthLink } from "./auth-link";
import { type ForgotPasswordValues, forgotPasswordSchema } from "./auth-schemas";
import { FormField } from "./form-field";
import { useShellForm } from "./use-shell-form";

export function ForgotPasswordPage() {
  const { t } = useTranslation();
  const { form, submitted, onSubmit } = useShellForm<ForgotPasswordValues>(forgotPasswordSchema, { email: "" });
  const { errors } = form.formState;

  return (
    <AuthCard
      testId="page-auth-forgot-password"
      title={t("auth.forgotPassword.title")}
      description={t("auth.forgotPassword.description")}
      footer={
        <AuthLink to="/auth/sign-in" testId="auth-link-sign-in">
          {t("auth.forgotPassword.backToSignIn")}
        </AuthLink>
      }
    >
      <form noValidate onSubmit={onSubmit} data-testid="auth-form" className="flex flex-col gap-4">
        <FormField
          testId="email"
          label={t("auth.fields.email")}
          type="email"
          autoComplete="email"
          inputMode="email"
          error={errors.email}
          {...form.register("email")}
        />
        <Button type="submit" data-testid="auth-submit" className="w-full">
          {t("auth.forgotPassword.submit")}
        </Button>
        <NotAvailableNotice visible={submitted} />
      </form>
    </AuthCard>
  );
}
