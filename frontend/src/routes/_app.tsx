import { createFileRoute, Outlet, useMatches } from "@tanstack/react-router";

import { AppShell } from "@/components/shell/app-shell";
import type { PageMeta } from "@/components/shell/page-meta";

const FALLBACK_PAGE: PageMeta = { titleKey: "nav.overview", groupKey: "nav.groups.workspace" };

export const Route = createFileRoute("/_app")({
  component: AppLayout,
});

function AppLayout() {
  const page = useMatches({
    select: (matches) => matches.findLast((match) => match.staticData.page)?.staticData.page ?? FALLBACK_PAGE,
  });

  return (
    <AppShell page={page}>
      <Outlet />
    </AppShell>
  );
}
