import { useTranslation } from "react-i18next";

import { ThemeToggle } from "@/components/theme/theme-toggle";
import {
  Breadcrumb,
  BreadcrumbItem,
  BreadcrumbList,
  BreadcrumbPage,
  BreadcrumbSeparator,
} from "@/components/ui/breadcrumb";
import { Separator } from "@/components/ui/separator";
import { SidebarTrigger } from "@/components/ui/sidebar";

import { CommandPalette } from "./command-palette";
import { LocaleSwitcher } from "./locale-switcher";
import type { PageMeta } from "./page-meta";
import { UserMenu } from "./user-menu";

export function AppHeader({ page }: { page: PageMeta }) {
  const { t } = useTranslation();

  return (
    <header
      data-testid="app-header"
      className="bg-background sticky top-0 z-20 flex h-13 shrink-0 items-center gap-3 border-b px-4"
    >
      <SidebarTrigger data-testid="sidebar-toggle" aria-label={t("shell.toggleSidebar")} className="size-8" />
      <Separator orientation="vertical" className="h-5!" />
      <Breadcrumb data-testid="breadcrumb" aria-label={t("shell.breadcrumbLabel")}>
        <BreadcrumbList>
          {page.groupKey ? (
            <>
              <BreadcrumbItem className="text-muted-foreground">{t(page.groupKey)}</BreadcrumbItem>
              <BreadcrumbSeparator />
            </>
          ) : null}
          <BreadcrumbItem>
            <BreadcrumbPage>{t(page.titleKey)}</BreadcrumbPage>
          </BreadcrumbItem>
        </BreadcrumbList>
      </Breadcrumb>
      <div className="ml-auto flex items-center gap-1">
        <CommandPalette />
        <LocaleSwitcher />
        <ThemeToggle />
        <Separator orientation="vertical" className="mx-1 h-5!" />
        <UserMenu />
      </div>
    </header>
  );
}
