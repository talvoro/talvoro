import { useTranslation } from "react-i18next";

import { Button } from "@/components/ui/button";

import { AuthCard, NotAvailableNotice } from "./auth-card";
import { AuthLink } from "./auth-link";
import { type SignInValues, signInSchema } from "./auth-schemas";
import { FormField } from "./form-field";
import { useShellForm } from "./use-shell-form";

export function SignInPage() {
  const { t } = useTranslation();
  const { form, submitted, onSubmit } = useShellForm<SignInValues>(signInSchema, { email: "", password: "" });
  const { errors } = form.formState;

  return (
    <AuthCard
      testId="page-auth-sign-in"
      title={t("auth.signIn.title")}
      description={t("auth.signIn.description")}
      footer={
        <>
          <span>{t("auth.signIn.noAccount")}</span>
          <AuthLink to="/auth/sign-up" testId="auth-link-sign-up">
            {t("auth.signIn.signUpLink")}
          </AuthLink>
        </>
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
        <FormField
          testId="password"
          label={t("auth.fields.password")}
          type="password"
          autoComplete="current-password"
          error={errors.password}
          {...form.register("password")}
        />
        <div className="-mt-1 flex justify-end text-sm">
          <AuthLink to="/auth/forgot-password" testId="auth-link-forgot-password">
            {t("auth.signIn.forgotPasswordLink")}
          </AuthLink>
        </div>
        <Button type="submit" data-testid="auth-submit" className="w-full">
          {t("auth.signIn.submit")}
        </Button>
        <NotAvailableNotice visible={submitted} />
      </form>
    </AuthCard>
  );
}
