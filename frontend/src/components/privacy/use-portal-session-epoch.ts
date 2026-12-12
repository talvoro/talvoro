import { useCallback, useSyncExternalStore } from "react";

import { useQueryClient } from "@tanstack/react-query";

import { getPortalSessionEpoch, subscribeToPortalSession } from "@/lib/portal";

export function usePortalSessionEpoch(): string {
  const queryClient = useQueryClient();
  const subscribe = useCallback(
    (listener: () => void) => subscribeToPortalSession(queryClient, listener),
    [queryClient],
  );
  const getSnapshot = useCallback(() => getPortalSessionEpoch(queryClient), [queryClient]);
  return useSyncExternalStore(subscribe, getSnapshot, getSnapshot);
}
