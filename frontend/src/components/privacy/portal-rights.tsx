import type { ReactNode } from "react";

import { useMutation, useQueryClient } from "@tanstack/react-query";
import { Link } from "@tanstack/react-router";

import { Download, MessageSquare, Trash2 } from "lucide-react";
import { useTranslation } from "react-i18next";

import { AuthNotice } from "@/components/auth/auth-card";
import { Button } from "@/components/ui/button";
import { saveJsonFile } from "@/lib/download";
import { downloadPortalExport, EXPORT_FILE_NAME, isSignedOutOfPortal, PORTAL_ME_QUERY_KEY } from "@/lib/portal";

import { PortalSection } from "./portal-section";
import { usePortalSessionEnded } from "./use-portal-session-ended";

function RightRow({
  testId,
  title,
  description,
  action,
  children,
}: {
  testId: string;
  title: string;
  description: string;
  action: ReactNode;
  children?: ReactNode;
}) {
  return (
    <li data-testid={testId} className="flex flex-col gap-3 border-b p-5 last:border-b-0">
      <div className="flex flex-wrap items-start justify-between gap-4">
        <div className="flex min-w-0 flex-1 flex-col gap-1">
          <h3 className="font-display text-base font-semibold tracking-tight">{title}</h3>
          <p className="text-muted-foreground text-sm">{description}</p>
        </div>
        {action}
      </div>
      {children}
    </li>
  );
}

/**
 * The candidate's rights over their data (spec §7.5, §7.6, §9 S8): download it, ask for a human
 * review or dispute it, and erase it. Erasing opens its own page, which explains what it does and
 * asks for confirmation; nothing here acts on the data except the download.
 */
export function PortalRights({ organizationSlug }: { organizationSlug: string }) {
  const { t } = useTranslation();
  const queryClient = useQueryClient();
  const sessionEnded = usePortalSessionEnded(organizationSlug);
  // The export is saved inside the request, for the session that started it only: a sign-out or a
  // replaced session cancels it. The mutation keeps only whether it was saved, never the document.
  const download = useMutation({
    mutationFn: () => downloadPortalExport(queryClient, (data) => saveJsonFile(data, EXPORT_FILE_NAME)),
    gcTime: 0,
    onSuccess: (saved) => {
      if (saved) {
        // Each export is recorded as a completed request: the list shows it.
        void queryClient.invalidateQueries({ queryKey: PORTAL_ME_QUERY_KEY });
      }
    },
    onError: (error) => {
      sessionEnded(error);
    },
  });
  const downloadFailed = download.isError && !isSignedOutOfPortal(download.error);

  return (
    <PortalSection id="privacy-rights" title={t("privacy.rights.title")} description={t("privacy.rights.description")}>
      <ul className="bg-card text-card-foreground flex flex-col rounded-md border">
        <RightRow
          testId="privacy-right-export"
          title={t("privacy.rights.export.title")}
          description={t("privacy.rights.export.description")}
          action={
            <Button
              variant="outline"
              data-testid="privacy-export-download"
              disabled={download.isPending}
              onClick={() => download.mutate()}
            >
              <Download size={16} strokeWidth={1.75} aria-hidden="true" />
              {download.isPending ? t("privacy.rights.export.downloading") : t("privacy.rights.export.download")}
            </Button>
          }
        >
          <div role="status" aria-live="polite">
            {download.isSuccess && download.data ? (
              <AuthNotice testId="privacy-export-done">
                <p>{t("privacy.rights.export.done", { file: EXPORT_FILE_NAME })}</p>
              </AuthNotice>
            ) : null}
          </div>
          <div role="alert" aria-live="assertive">
            {downloadFailed ? (
              <AuthNotice testId="privacy-export-error" tone="error">
                <p>{t("privacy.rights.export.failed")}</p>
              </AuthNotice>
            ) : null}
          </div>
        </RightRow>
        <RightRow
          testId="privacy-right-review"
          title={t("privacy.rights.review.title")}
          description={t("privacy.rights.review.description")}
          action={
            <Button variant="outline" asChild>
              <Link
                to="/privacy/$organizationSlug/requests/new"
                params={{ organizationSlug }}
                data-testid="privacy-review-new"
              >
                <MessageSquare size={16} strokeWidth={1.75} aria-hidden="true" />
                {t("privacy.rights.review.action")}
              </Link>
            </Button>
          }
        />
        <RightRow
          testId="privacy-right-erasure"
          title={t("privacy.rights.erasure.title")}
          description={t("privacy.rights.erasure.description")}
          action={
            <Button variant="outline" asChild>
              <Link
                to="/privacy/$organizationSlug/erase"
                params={{ organizationSlug }}
                data-testid="privacy-erase-open"
              >
                <Trash2 size={16} strokeWidth={1.75} aria-hidden="true" />
                {t("privacy.rights.erasure.action")}
              </Link>
            </Button>
          }
        />
      </ul>
    </PortalSection>
  );
}
