import { useMemo } from "react";

import { type NoticeSpan, parseNotice } from "@/lib/notice-markdown";
import { cn } from "@/lib/utils";

/**
 * A notice's text as the API filled it for this controller: the organization's legal text, not app
 * copy, so the browser does not translate it and the E2E string audit skips it. `lang` is the
 * notice's locale, which is the candidate's and may differ from the app's.
 */
const USER_CONTENT = { "data-user-content": "", translate: "no" } as const;

type HeadingTag = "h2" | "h3" | "h4" | "h5" | "h6";
const HEADING_TAGS: readonly HeadingTag[] = ["h2", "h3", "h4", "h5", "h6"];

function Spans({ spans }: { spans: NoticeSpan[] }) {
  return spans.map((span, index) =>
    span.bold ? (
      // biome-ignore lint/suspicious/noArrayIndexKey: spans never move; their order is the text's.
      <strong key={index} className="text-foreground font-semibold">
        {span.text}
      </strong>
    ) : (
      // biome-ignore lint/suspicious/noArrayIndexKey: spans never move; their order is the text's.
      <span key={index}>{span.text}</span>
    ),
  );
}

/**
 * Renders a notice (`notice-markdown.ts`) in full, in a bordered region: the candidate reads the
 * whole text their decision records. A notice heading of level `n` becomes `h{n + headingOffset}`,
 * so it nests under the section that shows it.
 */
export function NoticeText({
  text,
  lang,
  testId,
  label,
  headingOffset = 2,
  className,
}: {
  text: string;
  lang: string;
  testId: string;
  /** The accessible name of the region. */
  label: string;
  headingOffset?: number;
  className?: string;
}) {
  const blocks = useMemo(() => parseNotice(text), [text]);
  return (
    <section
      aria-label={label}
      data-testid={testId}
      lang={lang}
      {...USER_CONTENT}
      className={cn(
        "bg-background text-muted-foreground flex flex-col gap-3 rounded-md border p-4 text-sm leading-relaxed",
        className,
      )}
    >
      {blocks.map((block, index) => {
        if (block.kind === "heading") {
          const Tag = HEADING_TAGS[Math.min(block.level + headingOffset, 6) - 2] ?? "h6";
          return (
            // biome-ignore lint/suspicious/noArrayIndexKey: blocks never move; their order is the text's.
            <Tag key={index} className="font-display text-foreground text-base font-semibold tracking-tight">
              <Spans spans={block.spans} />
            </Tag>
          );
        }
        if (block.kind === "list") {
          return (
            // biome-ignore lint/suspicious/noArrayIndexKey: blocks never move; their order is the text's.
            <ul key={index} className="flex list-disc flex-col gap-1 pl-5">
              {block.items.map((item, itemIndex) => (
                // biome-ignore lint/suspicious/noArrayIndexKey: items never move; their order is the text's.
                <li key={itemIndex}>
                  <Spans spans={item} />
                </li>
              ))}
            </ul>
          );
        }
        return (
          // biome-ignore lint/suspicious/noArrayIndexKey: blocks never move; their order is the text's.
          <p key={index}>
            <Spans spans={block.spans} />
          </p>
        );
      })}
    </section>
  );
}
