import { createFileRoute } from "@tanstack/react-router";

import { NOT_FOUND_PAGE, NotFoundContent } from "@/components/shell/not-found-page";

// Every unknown path renders the not-found page inside the app layout (AC-R5). A catch-all route,
// rather than the root not-found boundary, keeps the client tree identical to the prerendered shell.
export const Route = createFileRoute("/_app/$")({
  staticData: { page: NOT_FOUND_PAGE },
  component: NotFoundContent,
});
