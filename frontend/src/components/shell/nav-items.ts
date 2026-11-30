import type { LucideIcon } from "lucide-react";
import {
  Briefcase,
  CalendarClock,
  FileText,
  Inbox,
  KanbanSquare,
  LayoutGrid,
  Settings,
  ShieldCheck,
  Users,
  UsersRound,
} from "lucide-react";

type NavLabelKey = `nav.${
  | "overview"
  | "jobs"
  | "candidates"
  | "pipeline"
  | "interviews"
  | "inbox"
  | "documents"
  | "settings"
  | "settingsTeam"
  | "settingsRoles"}`;

export type NavItem = {
  /** Translation key of the label and of the page heading (spec section 4). */
  labelKey: NavLabelKey;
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

/** The sidebar Settings link; `/settings` redirects to its first sub-page (AC-R3). */
export const SETTINGS_NAV: NavItem = {
  labelKey: "nav.settings",
  to: "/settings",
  testId: "nav-settings",
  icon: Settings,
};

/** Settings sub-pages, in sub-nav order (spec section 4). */
export const SETTINGS_SUB_NAV: readonly NavItem[] = [
  { labelKey: "nav.settingsTeam", to: "/settings/team", testId: "nav-settings-team", icon: UsersRound },
  { labelKey: "nav.settingsRoles", to: "/settings/roles", testId: "nav-settings-roles", icon: ShieldCheck },
];
