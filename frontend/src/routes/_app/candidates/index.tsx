import { createFileRoute } from "@tanstack/react-router";

import { CandidatesPage } from "@/components/candidates/candidates-page";
import { RequireAccess } from "@/components/shell/forbidden-page";
import { shellPage } from "@/components/shell/route-shell-page";
import { type ConsentFilter, parseConsentList, parseQuery } from "@/lib/list-filters";

const page = shellPage("candidates");

/** `q`: candidate-name search text. `consent`: the selected consent states, repeated or comma-joined. */
export type CandidatesSearch = { q?: string; consent?: ConsentFilter[] };

export const Route = createFileRoute("/_app/candidates/")({
  validateSearch: (search: Record<string, unknown>): CandidatesSearch => {
    const query = parseQuery(search.q);
    const consents = parseConsentList(search.consent);
    return {
      ...(query ? { q: query } : {}),
      ...(consents.length > 0 ? { consent: consents } : {}),
    };
  },
  staticData: { page: page.meta },
  component: CandidatesRoute,
});

function CandidatesRoute() {
  const { q, consent } = Route.useSearch();
  const navigate = Route.useNavigate();
  return (
    <RequireAccess access={page.item.access}>
      <CandidatesPage
        filters={{ query: q ?? "", consents: consent ?? [] }}
        onFiltersChange={(next) =>
          void navigate({
            search: {
              ...(next.query.trim() ? { q: next.query.trim() } : {}),
              ...(next.consents.length > 0 ? { consent: next.consents } : {}),
            },
            replace: true,
          })
        }
      />
    </RequireAccess>
  );
}
