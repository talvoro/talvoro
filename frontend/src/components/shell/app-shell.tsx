import { type ReactNode, useCallback, useState } from "react";

import { SidebarInset, SidebarProvider } from "@/components/ui/sidebar";
import { readPreference, STORAGE_KEYS, writePreference } from "@/lib/preferences";
import { useReadiness } from "@/lib/readiness";

import { AppHeader } from "./app-header";
import { AppSidebar } from "./app-sidebar";
import type { PageMeta } from "./page-meta";
import { useDocumentTitle } from "./use-document-title";

function readSidebarOpen(): boolean {
  return readPreference(STORAGE_KEYS.sidebar) !== "collapsed";
}

export function AppShell({ page, children }: { page: PageMeta; children: ReactNode }) {
  const [open, setOpenState] = useState(readSidebarOpen);
  useDocumentTitle(page);
  // Non-visual: the shell's one API call, `GET /readyz` through the generated client (spec section 5.8).
  useReadiness();

  const setOpen = useCallback((next: boolean) => {
    writePreference(STORAGE_KEYS.sidebar, next ? "expanded" : "collapsed");
    setOpenState(next);
  }, []);

  return (
    <SidebarProvider open={open} onOpenChange={setOpen}>
      <AppSidebar />
      <SidebarInset className="min-w-0">
        <AppHeader page={page} />
        <main className="mx-auto w-full max-w-[1440px] flex-1 p-6">{children}</main>
      </SidebarInset>
    </SidebarProvider>
  );
}
