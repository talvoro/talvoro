import type { ParseKeys } from "i18next";

/** What the header breadcrumb and `document.title` show for the current page. */
export type PageMeta = {
  /** Page heading key (spec section 4). */
  titleKey: ParseKeys;
  /** Sidebar group key, shown as the first breadcrumb item. */
  groupKey?: ParseKeys;
};

declare module "@tanstack/react-router" {
  interface StaticDataRouteOption {
    page?: PageMeta;
  }
}
