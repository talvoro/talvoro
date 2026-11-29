import { describe, expect, it } from "vitest";

import { listFiles, readSource, SRC_ROOT } from "./source-files";

const COMPONENT_FILES = listFiles(SRC_ROOT).filter((path) => path.endsWith(".tsx"));

const PALETTE =
  "slate|gray|zinc|neutral|stone|red|orange|amber|yellow|lime|green|emerald|teal|cyan|sky|blue|indigo|violet|purple|fuchsia|pink|rose";
const UTILITY =
  "bg|text|border|border-[trblxy]|ring|ring-offset|outline|fill|stroke|from|via|to|divide|shadow|decoration|accent|caret|placeholder";

/** AC-G9: hardcoded colors and raw palette classes in components. */
const HARDCODED_COLOR_PATTERNS: readonly [string, RegExp][] = [
  ["hex color", /#[0-9a-fA-F]{3,8}\b/],
  ["rgb() color", /\brgba?\(/],
  ["hsl() color", /\bhsla?\(/],
  ["oklch() color", /\boklch\(/],
  ["raw palette class", new RegExp(`\\b(?:${UTILITY})-(?:white|black|(?:${PALETTE})-\\d{2,3})\\b`)],
];

/** BRAND_GUIDELINES.md section 5 and theming rule 6. */
const BANNED_STYLE_PATTERNS: readonly [string, RegExp][] = [
  ["glassmorphism", /\bbackdrop-blur/],
  ["heavy shadow", /\bshadow-(?:lg|xl|2xl)\b/],
  ["gradient", /\bbg-(?:linear|radial|conic|gradient)-/],
  ["sparkle icon", /\bSparkles?\b/],
];

function findViolations(patterns: readonly [string, RegExp][]): string[] {
  return COMPONENT_FILES.flatMap((path) =>
    readSource(path)
      .split("\n")
      .flatMap((line, index) =>
        patterns.filter(([, pattern]) => pattern.test(line)).map(([name]) => `${path}:${index + 1} ${name}`),
      ),
  );
}

describe("design rules", () => {
  it("scans the component files", () => {
    expect(COMPONENT_FILES.length).toBeGreaterThan(0);
  });

  it("use semantic color tokens only (AC-G9)", () => {
    expect(findViolations(HARDCODED_COLOR_PATTERNS)).toEqual([]);
  });

  it("contain no banned AI-slop styles", () => {
    expect(findViolations(BANNED_STYLE_PATTERNS)).toEqual([]);
  });

  it("detect each kind of hardcoded color", () => {
    const samples = [
      'className="text-white"',
      'className="bg-zinc-900"',
      "color: #14B8A6",
      "rgb(0 0 0)",
      "hsl(0 0% 0%)",
    ];
    for (const sample of samples) {
      expect(HARDCODED_COLOR_PATTERNS.some(([, pattern]) => pattern.test(sample))).toBe(true);
    }
    expect(HARDCODED_COLOR_PATTERNS.some(([, pattern]) => pattern.test('className="bg-signal text-foreground"'))).toBe(
      false,
    );
  });

  it("contain no `any` and no `@ts-ignore` (AC-B3)", () => {
    const sourceFiles = listFiles(SRC_ROOT).filter(
      (path) => /\.tsx?$/.test(path) && !path.endsWith("routeTree.gen.ts"),
    );
    const violations = sourceFiles.filter((path) =>
      /:\s*any\b|\bas any\b|<any>|@ts-ignore|@ts-nocheck/.test(readSource(path)),
    );
    expect(violations).toEqual([]);
  });
});
