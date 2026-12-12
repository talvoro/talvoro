import { useCallback } from "react";

import { useQueryClient } from "@tanstack/react-query";
import { useNavigate } from "@tanstack/react-router";

import { endPortalSession, isSignedOutOfPortal } from "@/lib/portal";

/**
 * Handles a portal call's failure when the session ended (`401`): forgets what the portal loaded
 * and shows the request form with the reason. Returns whether it did, so the caller shows its own
 * message for any other failure. Invalidating alone would keep the cached overview on screen and
 * hide the failure.
 */
export function usePortalSessionEnded(organizationSlug: string): (error: unknown) => boolean {
  const queryClient = useQueryClient();
  const navigate = useNavigate();
  return useCallback(
    (error: unknown) => {
      if (!isSignedOutOfPortal(error)) {
        return false;
      }
      endPortalSession(queryClient);
      void navigate({
        to: "/privacy/$organizationSlug",
        params: { organizationSlug },
        search: { notice: "session-ended" },
        replace: true,
      });
      return true;
    },
    [queryClient, navigate, organizationSlug],
  );
}
