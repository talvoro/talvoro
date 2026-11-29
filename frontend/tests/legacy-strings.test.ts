import { describe, expect, it } from "vitest";

import { LEGACY_STRINGS } from "../e2e/fixtures/legacy-strings";
import { listFiles, readSource, SRC_ROOT } from "./source-files";

describe("legacy template strings (AC-G2)", () => {
  it("cover the template's product name, author, demo people, emails, and companies", () => {
    for (const expected of ["Studio Admin", "arhamkhnz", "Arham Khan", "hello@arhamkhnz.com", "Acme Corp"]) {
      expect(LEGACY_STRINGS).toContain(expected);
    }
  });

  it("appear in no file under frontend/src/", () => {
    const needles = LEGACY_STRINGS.map((entry) => entry.toLowerCase());
    const hits = listFiles(SRC_ROOT).flatMap((path) => {
      const content = readSource(path).toLowerCase();
      return needles.filter((needle) => content.includes(needle)).map((needle) => `${path}: ${needle}`);
    });
    expect(hits).toEqual([]);
  });
});
