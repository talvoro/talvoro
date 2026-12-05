import { useTranslation } from "react-i18next";

import {
  PRIVACY_REQUEST_KINDS,
  PRIVACY_REQUEST_STATUSES,
  type PrivacyRequestKind,
  type PrivacyRequestStatus,
  type ReviewResolution,
} from "@/lib/candidates";

function isKind(kind: string): kind is PrivacyRequestKind {
  return (PRIVACY_REQUEST_KINDS as readonly string[]).includes(kind);
}

function isStatus(status: string): status is PrivacyRequestStatus {
  return (PRIVACY_REQUEST_STATUSES as readonly string[]).includes(status);
}

/**
 * The names of request kinds, statuses, and resolutions in the UI locale. A kind or status a newer
 * API adds is shown by its ID rather than as a raw translation key.
 */
export function useRequestLabels() {
  const { t } = useTranslation();
  return {
    kind: (kind: string) => (isKind(kind) ? t(`candidates.requests.kinds.${kind}`) : kind),
    status: (status: string) => (isStatus(status) ? t(`candidates.requests.statuses.${status}`) : status),
    resolution: (resolution: ReviewResolution) => t(`candidates.requests.resolutions.${resolution}`),
  };
}
