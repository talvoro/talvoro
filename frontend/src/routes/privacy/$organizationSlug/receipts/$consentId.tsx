import { createFileRoute } from "@tanstack/react-router";

import { ConsentReceiptPage } from "@/components/privacy/consent-receipt-page";

export const Route = createFileRoute("/privacy/$organizationSlug/receipts/$consentId")({
  staticData: { page: { titleKey: "privacy.receipt.title" } },
  component: ConsentReceiptPage,
});
