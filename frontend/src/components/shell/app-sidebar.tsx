import { Link } from "@tanstack/react-router";

import { useTranslation } from "react-i18next";

import {
  Sidebar,
  SidebarContent,
  SidebarFooter,
  SidebarGroup,
  SidebarGroupContent,
  SidebarGroupLabel,
  SidebarHeader,
  SidebarMenu,
  SidebarMenuButton,
  SidebarMenuItem,
} from "@/components/ui/sidebar";

import { type NavItem, SETTINGS_NAV, WORKSPACE_NAV } from "./nav-items";

// The active item gets the Signal Teal indicator (theming rule 7). TanStack Router sets
// `aria-current="page"` on the active link.
const ACTIVE_LINK_CLASSES =
  "relative aria-[current=page]:bg-sidebar-accent aria-[current=page]:font-medium aria-[current=page]:text-sidebar-accent-foreground aria-[current=page]:before:absolute aria-[current=page]:before:inset-y-1.5 aria-[current=page]:before:left-0 aria-[current=page]:before:w-0.5 aria-[current=page]:before:rounded-full aria-[current=page]:before:bg-signal";

function NavLink({ item }: { item: NavItem }) {
  const { t } = useTranslation();
  const label = t(item.labelKey);
  const Icon = item.icon;

  return (
    <SidebarMenuItem>
      <SidebarMenuButton asChild tooltip={label} className={ACTIVE_LINK_CLASSES}>
        <Link to={item.to} activeOptions={{ exact: item.to === "/" }} data-testid={item.testId}>
          <Icon size={16} strokeWidth={1.75} aria-hidden="true" />
          <span>{label}</span>
        </Link>
      </SidebarMenuButton>
    </SidebarMenuItem>
  );
}

export function AppSidebar() {
  const { t } = useTranslation();

  return (
    <Sidebar
      collapsible="icon"
      data-testid="app-sidebar"
      aria-label={t("shell.navigationLabel")}
      mobileTitle={t("shell.navigationLabel")}
      mobileDescription={t("shell.mobileNavigationDescription")}
    >
      <SidebarHeader className="border-sidebar-border h-13 justify-center border-b px-3 group-data-[collapsible=icon]:px-3">
        <Link
          to="/"
          className="focus-visible:ring-sidebar-ring flex items-center gap-2 rounded-md outline-hidden focus-visible:ring-2"
          aria-label={t("shell.home")}
          data-testid="sidebar-home"
        >
          <img
            src="/talvoro-mark-dark.svg"
            alt=""
            width={32}
            height={32}
            className="size-8 shrink-0 dark:hidden"
            data-testid="sidebar-mark-light-theme"
          />
          <img
            src="/talvoro-mark-light.svg"
            alt=""
            width={32}
            height={32}
            className="hidden size-8 shrink-0 dark:block"
            data-testid="sidebar-mark-dark-theme"
          />
          <span className="font-display text-sidebar-foreground text-base font-semibold tracking-tight group-data-[collapsible=icon]:hidden">
            {t("common.appName")}
          </span>
        </Link>
      </SidebarHeader>
      <SidebarContent>
        <SidebarGroup className="group-data-[collapsible=icon]:px-3">
          <SidebarGroupLabel className="text-muted-foreground">{t("nav.groups.workspace")}</SidebarGroupLabel>
          <SidebarGroupContent>
            <SidebarMenu>
              {WORKSPACE_NAV.map((item) => (
                <NavLink key={item.testId} item={item} />
              ))}
            </SidebarMenu>
          </SidebarGroupContent>
        </SidebarGroup>
      </SidebarContent>
      <SidebarFooter className="border-sidebar-border border-t group-data-[collapsible=icon]:px-3">
        <SidebarMenu>
          <NavLink item={SETTINGS_NAV} />
        </SidebarMenu>
      </SidebarFooter>
    </Sidebar>
  );
}
