import { useMutation, useQueryClient } from "@tanstack/react-query";

import { CircleAlert } from "lucide-react";
import { useTranslation } from "react-i18next";

import {
  AlertDialog,
  AlertDialogCancel,
  AlertDialogContent,
  AlertDialogDescription,
  AlertDialogFooter,
  AlertDialogHeader,
  AlertDialogTitle,
} from "@/components/ui/alert-dialog";
import { Button } from "@/components/ui/button";
import { isApiError } from "@/lib/api-client";
import { removeLlmCredentials } from "@/lib/llm-credentials";

/**
 * Confirms removing the configuration and its key. It stays open until the API answers, so a
 * failure is shown here, translated.
 */
export function RemoveConfigurationDialog({
  open,
  onClose,
  onRemoved,
}: {
  open: boolean;
  onClose: () => void;
  onRemoved: () => void;
}) {
  return (
    <AlertDialog open={open} onOpenChange={(next) => (next ? undefined : onClose())}>
      {open ? <RemoveConfigurationContent onRemoved={onRemoved} /> : null}
    </AlertDialog>
  );
}

function RemoveConfigurationContent({ onRemoved }: { onRemoved: () => void }) {
  const { t } = useTranslation();
  const queryClient = useQueryClient();
  const mutation = useMutation({ mutationFn: () => removeLlmCredentials(queryClient), onSuccess: onRemoved });
  const error = (() => {
    if (!mutation.isError) {
      return null;
    }
    return isApiError(mutation.error) && mutation.error.status === 403
      ? t("settings.ai.errors.forbidden")
      : t("settings.ai.errors.failed");
  })();

  return (
    <AlertDialogContent data-testid="ai-settings-remove-dialog">
      <AlertDialogHeader>
        <AlertDialogTitle>{t("settings.ai.remove.title")}</AlertDialogTitle>
        <AlertDialogDescription>{t("settings.ai.remove.description")}</AlertDialogDescription>
      </AlertDialogHeader>
      {error ? (
        <p
          role="alert"
          data-testid="ai-settings-remove-error"
          className="text-destructive flex items-start gap-2 text-sm font-medium"
        >
          <CircleAlert size={16} strokeWidth={1.75} aria-hidden="true" className="mt-0.5 shrink-0" />
          {error}
        </p>
      ) : null}
      <AlertDialogFooter>
        <AlertDialogCancel data-testid="ai-settings-remove-cancel">{t("settings.ai.remove.cancel")}</AlertDialogCancel>
        <Button
          variant="destructive"
          disabled={mutation.isPending}
          onClick={() => mutation.mutate()}
          data-testid="ai-settings-remove-confirm"
        >
          {t("settings.ai.remove.confirm")}
        </Button>
      </AlertDialogFooter>
    </AlertDialogContent>
  );
}
