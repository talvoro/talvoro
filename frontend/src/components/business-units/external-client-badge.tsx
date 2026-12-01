import { useTranslation } from "react-i18next";

import { Badge } from "@/components/ui/badge";

/** Marks an RPO agency's external client unit (glossary "External client business unit"). */
export function ExternalClientBadge({ testId }: { testId?: string }) {
  const { t } = useTranslation();

  return (
    <Badge variant="outline" className="text-muted-foreground shrink-0 font-normal" data-testid={testId}>
      {t("settings.businessUnits.externalClient")}
    </Badge>
  );
}
