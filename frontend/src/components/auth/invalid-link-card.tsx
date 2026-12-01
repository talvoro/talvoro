import { useTranslation } from "react-i18next";

import { AuthCard, AuthNotice } from "./auth-card";
import { AuthLink } from "./auth-link";

/**
 * An emailed link the API refused, or one opened without its token (spec §11 S7 AC 2 and AC 3).
 * One message for every cause (unknown, expired, used, revoked, replaced), as the API gives one
 * answer for all of them, with the way forward: sign in, or ask for a new reset link.
 */
export function InvalidLinkCard({ kind }: { kind: "invitation" | "reset" }) {
  const { t } = useTranslation();
  const copy =
    kind === "invitation"
      ? { title: t("auth.invalidLink.invitationTitle"), description: t("auth.invalidLink.invitationDescription") }
      : { title: t("auth.invalidLink.resetTitle"), description: t("auth.invalidLink.resetDescription") };

  return (
    <AuthCard
      testId="page-auth-invalid-link"
      title={copy.title}
      description={copy.description}
      footer={
        kind === "reset" ? (
          <AuthLink to="/auth/forgot-password" testId="auth-link-forgot-password">
            {t("auth.invalidLink.requestNewLink")}
          </AuthLink>
        ) : null
      }
    >
      <div role="alert" aria-live="assertive">
        <AuthNotice testId="invalid-link" tone="error">
          <p>{t("auth.invalidLink.message")}</p>
        </AuthNotice>
      </div>
      <AuthLink to="/auth/sign-in" testId="auth-link-sign-in">
        {t("auth.invalidLink.signIn")}
      </AuthLink>
    </AuthCard>
  );
}
