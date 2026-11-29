import type { LucideIcon } from "lucide-react";
import { Briefcase, CalendarClock, FileText, Inbox, KanbanSquare, LayoutGrid, Settings, Users } from "lucide-react";

export type NavItem = {
  /** Translation key of the label and of the page heading (spec section 4). */
  labelKey: `nav.${"overview" | "jobs" | "candidates" | "pipeline" | "interviews" | "inbox" | "documents" | "settings"}`;
  to: string;
  testId: string;
  icon: LucideIcon;
};

/** Workspace routes, in sidebar order (spec section 4). */
export const WORKSPACE_NAV: readonly NavItem[] = [
  { labelKey: "nav.overview", to: "/", testId: "nav-overview", icon: LayoutGrid },
  { labelKey: "nav.jobs", to: "/jobs", testId: "nav-jobs", icon: Briefcase },
  { labelKey: "nav.candidates", to: "/candidates", testId: "nav-candidates", icon: Users },
  { labelKey: "nav.pipeline", to: "/pipeline", testId: "nav-pipeline", icon: KanbanSquare },
  { labelKey: "nav.interviews", to: "/interviews", testId: "nav-interviews", icon: CalendarClock },
  { labelKey: "nav.inbox", to: "/inbox", testId: "nav-inbox", icon: Inbox },
  { labelKey: "nav.documents", to: "/documents", testId: "nav-documents", icon: FileText },
];

export const SETTINGS_NAV: NavItem = {
  labelKey: "nav.settings",
  to: "/settings",
  testId: "nav-settings",
  icon: Settings,
};
