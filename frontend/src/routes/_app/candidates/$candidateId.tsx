import { createFileRoute } from "@tanstack/react-router";

import { CandidatePage } from "@/components/candidates/candidate-page";
import { RequireAccess } from "@/components/shell/forbidden-page";
import { shellPage } from "@/components/shell/route-shell-page";

const page = shellPage("candidates");

export const Route = createFileRoute("/_app/candidates/$candidateId")({
  staticData: { page: { titleKey: "candidates.detail.pageTitle", groupKey: "nav.groups.workspace" } },
  component: CandidateRoute,
});

function CandidateRoute() {
  const { candidateId } = Route.useParams();
  return (
    <RequireAccess access={page.item.access}>
      <CandidatePage candidateId={candidateId} />
    </RequireAccess>
  );
}
