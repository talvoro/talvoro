import { describe, expect, it } from "vitest";

import { readLinkToken } from "./link-token";

describe("readLinkToken (spec §4, links with tokens)", () => {
  it("reads the token of the fragment", () => {
    expect(readLinkToken("#token=abc_DEF-123")).toBe("abc_DEF-123");
    expect(readLinkToken("token=abc")).toBe("abc");
    expect(readLinkToken("#other=1&token=abc")).toBe("abc");
  });

  it("finds no token in an empty, blank, or unrelated fragment", () => {
    expect(readLinkToken("")).toBeNull();
    expect(readLinkToken("#")).toBeNull();
    expect(readLinkToken("#token=")).toBeNull();
    expect(readLinkToken("#token=%20%20")).toBeNull();
    expect(readLinkToken("#abc")).toBeNull();
  });
});
