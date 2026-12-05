import { createFileRoute } from "@tanstack/react-router";

import { CandidatesPage } from "@/components/candidates/candidates-page";
import { RequireAccess } from "@/components/shell/forbidden-page";
import { shellPage } from "@/components/shell/route-shell-page";

const page = shellPage("candidates");

export const Route = createFileRoute("/_app/candidates/")({
  staticData: { page: page.meta },
  component: () => (
    <RequireAccess access={page.item.access}>
      <CandidatesPage />
    </RequireAccess>
  ),
});
