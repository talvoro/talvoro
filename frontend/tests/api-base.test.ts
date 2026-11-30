import { describe, expect, it } from "vitest";

import { buildUrl } from "@/lib/api-client";

import { apiBaseUrl } from "../e2e/support/api-base";

const ORIGIN = "http://127.0.0.1:4173";

describe("the E2E monitor's API base (AC-G6)", () => {
  it("matches the base the API client resolves, for every kind of VITE_API_BASE_URL", () => {
    for (const configured of [undefined, "", "  ", "/", "/api", "/api/", "/api//", "https://api.example.test/v1/"]) {
      expect(apiBaseUrl(ORIGIN, configured), String(configured)).toBe(buildUrl(configured, "", ORIGIN));
    }
  });

  it("is the origin root when VITE_API_BASE_URL is unset or empty", () => {
    expect(apiBaseUrl(ORIGIN, undefined)).toBe(`${ORIGIN}/`);
    expect(apiBaseUrl(ORIGIN, "")).toBe(`${ORIGIN}/`);
  });
});
