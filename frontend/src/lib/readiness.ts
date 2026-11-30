import { queryOptions, useQuery } from "@tanstack/react-query";

import { type ApiClient, apiClient } from "./api-client";

export const READINESS_QUERY_KEY = ["readiness"] as const;

/**
 * The API readiness probe (`GET /readyz`) as a React Query query. It renders nothing: the app
 * shell runs it so every page load proves the generated client reaches the API (spec section 5.8).
 */
export function readinessQueryOptions(client: ApiClient = apiClient) {
  return queryOptions({
    queryKey: READINESS_QUERY_KEY,
    queryFn: ({ signal }) => client.GET("/readyz", { signal }),
  });
}

/** Runs the readiness probe for the component's lifetime. A failure shows no UI. */
export function useReadiness() {
  return useQuery(readinessQueryOptions());
}
