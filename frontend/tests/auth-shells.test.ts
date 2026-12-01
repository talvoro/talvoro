import { describe, expect, it } from "vitest";

import { listFiles, readSource, SRC_ROOT } from "./source-files";

/** Every source file behind the `/auth/*` pages: their routes, the layout, and the auth components. */
const AUTH_FILES = listFiles(SRC_ROOT).filter(
  (path) =>
    /\.tsx?$/.test(path) &&
    !path.endsWith(".test.ts") &&
    (path.startsWith("src/components/auth/") || path === "src/routes/auth.tsx" || path.startsWith("src/routes/auth/")),
);

/**
 * The auth pages that call the API: sign-in (multi-tenant workspaces spec §11 S2, AC 2), and
 * forgot password, reset password, and invitation acceptance (§11 S7). Only these files may use
 * the app's client, through `src/lib/session.ts` and `src/lib/account-links.ts`, and React Query.
 * Every other auth file (the layout, the card, the fields, the routes) sends nothing.
 */
const API_FILES = [
  "src/routes/auth/sign-in.tsx",
  "src/components/auth/sign-in-page.tsx",
  "src/components/auth/sign-in-error.ts",
  "src/components/auth/forgot-password-page.tsx",
  "src/components/auth/reset-password-page.tsx",
  "src/components/auth/accept-invitation-page.tsx",
];

/** Imports that reach the API from an auth file other than through the account modules. */
const DIRECT_CLIENT_PATTERNS: readonly [string, RegExp][] = [
  ["api-client value import", /import\s+\{[^}]*\bapiClient\b[^}]*\}\s+from\s+["'][^"']*api-client["']/],
  ["query client import", /from\s+["'][^"']*query-client["']/],
];

/** A request that bypasses the generated client. Never allowed in an auth file. */
const RAW_NETWORK_PATTERNS: readonly [string, RegExp][] = [
  ["fetch call", /\bfetch\s*\(/],
  ["XMLHttpRequest", /\bXMLHttpRequest\b/],
  ["sendBeacon", /\bsendBeacon\b/],
  ["WebSocket or EventSource", /\b(?:WebSocket|EventSource)\b/],
  ["form action", /\baction=/],
];

/** API access through the app's client. Allowed in the sign-in files only. */
const API_PATTERNS: readonly [string, RegExp][] = [
  ["api-client import", /from\s+["'][^"']*api-client["']/],
  ["session import", /from\s+["'][^"']*lib\/session["']/],
  ["query client import", /from\s+["'][^"']*query-client["']/],
  ["React Query hook", /\buse(?:Query|Mutation|SuspenseQuery|InfiniteQuery|QueryClient)\b/],
];

function violations(files: readonly string[], patterns: readonly [string, RegExp][]): string[] {
  return files.flatMap((path) =>
    patterns.filter(([, pattern]) => pattern.test(readSource(path))).map(([name]) => `${path} ${name}`),
  );
}

describe("auth pages", () => {
  it("scan the auth routes and components", () => {
    expect(AUTH_FILES).toEqual(
      expect.arrayContaining([
        "src/routes/auth.tsx",
        "src/routes/auth/sign-in.tsx",
        "src/routes/auth/forgot-password.tsx",
        "src/routes/auth/accept-invitation.tsx",
        "src/routes/auth/reset-password.tsx",
        "src/components/auth/auth-layout.tsx",
        ...API_FILES,
      ]),
    );
  });

  it("have no sign-up page (Board answer 2A)", () => {
    expect(AUTH_FILES.filter((path) => /sign-?up/i.test(path))).toEqual([]);
    expect(violations(AUTH_FILES, [["sign-up link", /sign-up/]])).toEqual([]);
  });

  it("never send a request around the generated client", () => {
    expect(violations(AUTH_FILES, RAW_NETWORK_PATTERNS)).toEqual([]);
  });

  it("call the API only from the pages that need it; every other auth file sends nothing", () => {
    const others = AUTH_FILES.filter((path) => !API_FILES.includes(path));
    expect(others).toContain("src/components/auth/auth-card.tsx");
    expect(violations(others, API_PATTERNS)).toEqual([]);
  });

  it("reach the API only through the session and account modules, never the client itself", () => {
    expect(violations(AUTH_FILES, DIRECT_CLIENT_PATTERNS)).toEqual([]);
  });

  it("detect each kind of network call", () => {
    const samples = [
      'import { apiClient } from "@/lib/api-client";',
      'import { signIn } from "@/lib/session";',
      "await fetch('/api')",
      "new XMLHttpRequest()",
      "navigator.sendBeacon(url)",
      "useMutation({})",
      '<form action="/login">',
    ];
    for (const sample of samples) {
      expect(
        [...RAW_NETWORK_PATTERNS, ...API_PATTERNS].some(([, pattern]) => pattern.test(sample)),
        sample,
      ).toBe(true);
    }
  });
});
