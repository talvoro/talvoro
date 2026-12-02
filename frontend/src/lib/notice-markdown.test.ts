import { describe, expect, it } from "vitest";

import { parseNotice, parseSpans } from "./notice-markdown";

describe("parseSpans", () => {
  it("splits bold spans out of plain text", () => {
    expect(parseSpans("**Why:** to consider you.")).toEqual([
      { text: "Why:", bold: true },
      { text: " to consider you.", bold: false },
    ]);
    expect(parseSpans("a **b** c **d**")).toEqual([
      { text: "a ", bold: false },
      { text: "b", bold: true },
      { text: " c ", bold: false },
      { text: "d", bold: true },
    ]);
  });

  it("keeps an unmatched marker as text", () => {
    expect(parseSpans("2 ** 3")).toEqual([{ text: "2 ** 3", bold: false }]);
    expect(parseSpans("plain")).toEqual([{ text: "plain", bold: false }]);
  });

  it("never turns markup into anything but text", () => {
    expect(parseSpans("<script>x</script>")).toEqual([{ text: "<script>x</script>", bold: false }]);
  });
});

describe("parseNotice", () => {
  it("reads headings, paragraphs, and list items", () => {
    const notice = "# Title\n\nFirst line\nsecond line.\n\n- one\n- **two**\n\n## Sub\nLast.\n";
    expect(parseNotice(notice)).toEqual([
      { kind: "heading", level: 1, spans: [{ text: "Title", bold: false }] },
      { kind: "paragraph", spans: [{ text: "First line second line.", bold: false }] },
      {
        kind: "list",
        items: [[{ text: "one", bold: false }], [{ text: "two", bold: true }]],
      },
      { kind: "heading", level: 2, spans: [{ text: "Sub", bold: false }] },
      { kind: "paragraph", spans: [{ text: "Last.", bold: false }] },
    ]);
  });

  it("accepts Windows line endings and finds nothing in a blank notice", () => {
    expect(parseNotice("A\r\nB")).toEqual([{ kind: "paragraph", spans: [{ text: "A B", bold: false }] }]);
    expect(parseNotice(" \n\n ")).toEqual([]);
  });
});
