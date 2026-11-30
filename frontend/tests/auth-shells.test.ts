import { describe, expect, it } from "vitest";

import { listFiles, readSource, SRC_ROOT } from "./source-files";

/** Every source file behind the `/auth/*` pages: their routes, the layout, and the auth components. */
const AUTH_FILES = listFiles(SRC_ROOT).filter(
  (path) =>
    /\.tsx?$/.test(path) &&
    !path.endsWith(".test.ts") &&
    (path.startsWith("src/components/auth/") || path === "src/routes/auth.tsx" || path.startsWith("src/routes/auth/")),
);

/** Anything that could send a request from an auth shell (D2: `/auth/*` makes no network calls). */
const NETWORK_PATTERNS: readonly [string, RegExp][] = [
  ["api-client import", /from\s+["'][^"']*api-client["']/],
  ["query client import", /from\s+["'][^"']*query-client["']/],
  ["fetch call", /\bfetch\s*\(/],
  ["XMLHttpRequest", /\bXMLHttpRequest\b/],
  ["sendBeacon", /\bsendBeacon\b/],
  ["WebSocket or EventSource", /\b(?:WebSocket|EventSource)\b/],
  ["React Query hook", /\buse(?:Query|Mutation|SuspenseQuery|InfiniteQuery|QueryClient)\b/],
  ["form action", /\baction=/],
];

describe("auth shells", () => {
  it("scan the auth routes and components", () => {
    expect(AUTH_FILES).toEqual(
      expect.arrayContaining([
        "src/routes/auth.tsx",
        "src/routes/auth/sign-in.tsx",
        "src/routes/auth/sign-up.tsx",
        "src/routes/auth/forgot-password.tsx",
        "src/components/auth/auth-layout.tsx",
      ]),
    );
  });

  it("make no network calls and do not use the API client (D2)", () => {
    const violations = AUTH_FILES.flatMap((path) =>
      NETWORK_PATTERNS.filter(([, pattern]) => pattern.test(readSource(path))).map(([name]) => `${path} ${name}`),
    );
    expect(violations).toEqual([]);
  });

  it("detect each kind of network call", () => {
    const samples = [
      'import { apiClient } from "@/lib/api-client";',
      "await fetch('/api')",
      "new XMLHttpRequest()",
      "navigator.sendBeacon(url)",
      "useMutation({})",
      '<form action="/login">',
    ];
    for (const sample of samples) {
      expect(
        NETWORK_PATTERNS.some(([, pattern]) => pattern.test(sample)),
        sample,
      ).toBe(true);
    }
  });
});
