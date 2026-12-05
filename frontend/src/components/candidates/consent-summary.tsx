import { useTranslation } from "react-i18next";

import { ConsentStatusBadge } from "@/components/privacy/consent-status-badge";
import { MONO_CLASSES, USER_CONTENT, useFormatDate } from "@/components/privacy/portal-format";
import type { Candidate } from "@/lib/candidates";
import { CONSENT_PURPOSES } from "@/lib/portal";

/**
 * A candidate's consent per purpose (spec §7.1): the badge only, in the list, or with the date
 * since when it holds and when an active grant expires, on the detail page. Only the candidate
 * changes it, in the privacy portal.
 */
export function ConsentSummary({
  consents,
  testIdPrefix,
  detailed = false,
}: {
  consents: Candidate["consents"];
  testIdPrefix: string;
  detailed?: boolean;
}) {
  const { t } = useTranslation();
  const formatDate = useFormatDate();

  return (
    <dl className={detailed ? "flex flex-col divide-y" : "flex flex-col gap-1"} data-testid={testIdPrefix}>
      {CONSENT_PURPOSES.map((purpose) => {
        const state = consents[purpose];
        return (
          <div
            key={purpose}
            className={detailed ? "flex flex-wrap items-center justify-between gap-2 py-3" : "flex items-center gap-2"}
            data-testid={`${testIdPrefix}-${purpose}`}
            data-status={state.status}
          >
            <dt className={detailed ? "text-sm font-medium" : "text-muted-foreground w-36 shrink-0 text-xs"}>
              {t(`privacy.purposes.${purpose}.title`)}
            </dt>
            <dd className="flex flex-wrap items-center gap-3">
              {detailed && state.since ? (
                <span className="text-muted-foreground text-xs">
                  {t("candidates.detail.since")}{" "}
                  <span className={MONO_CLASSES} data-testid={`${testIdPrefix}-${purpose}-since`} {...USER_CONTENT}>
                    {formatDate(state.since)}
                  </span>
                </span>
              ) : null}
              {detailed && state.status === "active" && state.expires_at ? (
                <span className="text-muted-foreground text-xs">
                  {t("candidates.detail.expires")}{" "}
                  <span className={MONO_CLASSES} data-testid={`${testIdPrefix}-${purpose}-expires`} {...USER_CONTENT}>
                    {formatDate(state.expires_at)}
                  </span>
                </span>
              ) : null}
              <ConsentStatusBadge status={state.status} testId={`${testIdPrefix}-${purpose}-status`} />
            </dd>
          </div>
        );
      })}
    </dl>
  );
}
