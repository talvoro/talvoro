import { createFileRoute } from "@tanstack/react-router";

import { BusinessUnitPage } from "@/components/business-units/business-unit-page";

export const Route = createFileRoute("/_app/business-units/$businessUnitId")({
  staticData: { page: { titleKey: "businessUnit.title", groupKey: "nav.groups.workspace" } },
  component: BusinessUnitRoute,
});

function BusinessUnitRoute() {
  const { businessUnitId } = Route.useParams();
  // One page per unit: its queries and state never carry over to another unit.
  return <BusinessUnitPage key={businessUnitId} businessUnitId={businessUnitId} />;
}
