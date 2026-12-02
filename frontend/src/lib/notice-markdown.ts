/**
 * The Markdown subset of the Country Pack notices (`crates/ats-core/src/country_packs/<id>/notices/`):
 * headings (`#` to `######`), paragraphs separated by blank lines, list items (`- `), and `**bold**`
 * spans. The portal renders the parsed blocks as React elements, never as HTML, so a notice can
 * never inject markup. Anything else is shown as the text it is.
 */

/** A run of text, bold or not. */
export type NoticeSpan = { text: string; bold: boolean };

export type NoticeBlock =
  | { kind: "heading"; level: number; spans: NoticeSpan[] }
  | { kind: "paragraph"; spans: NoticeSpan[] }
  | { kind: "list"; items: NoticeSpan[][] };

const HEADING = /^(#{1,6})\s+(.*)$/;
const LIST_ITEM = /^[-*]\s+(.*)$/;

/** Splits `**bold**` spans out of a line. An unmatched `**` stays as text. */
export function parseSpans(text: string): NoticeSpan[] {
  const spans: NoticeSpan[] = [];
  let rest = text;
  for (let start = rest.indexOf("**"); start !== -1; start = rest.indexOf("**")) {
    const end = rest.indexOf("**", start + 2);
    if (end === -1) {
      break;
    }
    if (start > 0) {
      spans.push({ text: rest.slice(0, start), bold: false });
    }
    if (end > start + 2) {
      spans.push({ text: rest.slice(start + 2, end), bold: true });
    }
    rest = rest.slice(end + 2);
  }
  if (rest) {
    spans.push({ text: rest, bold: false });
  }
  return spans;
}

/** The blocks of a notice, in order. Lines of one paragraph are joined with a space. */
export function parseNotice(markdown: string): NoticeBlock[] {
  const blocks: NoticeBlock[] = [];
  let paragraph: string[] = [];
  let list: NoticeSpan[][] = [];

  const flush = () => {
    if (paragraph.length > 0) {
      blocks.push({ kind: "paragraph", spans: parseSpans(paragraph.join(" ")) });
      paragraph = [];
    }
    if (list.length > 0) {
      blocks.push({ kind: "list", items: list });
      list = [];
    }
  };

  for (const raw of markdown.replace(/\r\n?/g, "\n").split("\n")) {
    const line = raw.trim();
    if (!line) {
      flush();
      continue;
    }
    const heading = HEADING.exec(line);
    if (heading) {
      flush();
      blocks.push({ kind: "heading", level: heading[1]?.length ?? 1, spans: parseSpans(heading[2] ?? "") });
      continue;
    }
    const item = LIST_ITEM.exec(line);
    if (item) {
      if (paragraph.length > 0) {
        flush();
      }
      list.push(parseSpans(item[1] ?? ""));
      continue;
    }
    if (list.length > 0) {
      flush();
    }
    paragraph.push(line);
  }
  flush();
  return blocks;
}
