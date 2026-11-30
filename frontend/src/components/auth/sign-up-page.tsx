import { useTranslation } from "react-i18next";

import { Button } from "@/components/ui/button";

import { AuthCard, NotAvailableNotice } from "./auth-card";
import { AuthLink } from "./auth-link";
import { PASSWORD_MIN_LENGTH, type SignUpValues, signUpSchema } from "./auth-schemas";
import { FormField } from "./form-field";
import { useShellForm } from "./use-shell-form";

export function SignUpPage() {
  const { t } = useTranslation();
  const { form, submitted, onSubmit } = useShellForm<SignUpValues>(signUpSchema, {
    name: "",
    email: "",
    password: "",
  });
  const { errors } = form.formState;

  return (
    <AuthCard
      testId="page-auth-sign-up"
      title={t("auth.signUp.title")}
      description={t("auth.signUp.description")}
      footer={
        <>
          <span>{t("auth.signUp.haveAccount")}</span>
          <AuthLink to="/auth/sign-in" testId="auth-link-sign-in">
            {t("auth.signUp.signInLink")}
          </AuthLink>
        </>
      }
    >
      <form noValidate onSubmit={onSubmit} data-testid="auth-form" className="flex flex-col gap-4">
        <FormField
          testId="name"
          label={t("auth.fields.name")}
          type="text"
          autoComplete="name"
          error={errors.name}
          {...form.register("name")}
        />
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
          hint={t("auth.signUp.passwordHint", { min: PASSWORD_MIN_LENGTH })}
          type="password"
          autoComplete="new-password"
          error={errors.password}
          {...form.register("password")}
        />
        <Button type="submit" data-testid="auth-submit" className="w-full">
          {t("auth.signUp.submit")}
        </Button>
        <NotAvailableNotice visible={submitted} />
      </form>
    </AuthCard>
  );
}
