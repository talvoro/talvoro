import { Building2, ChevronsUpDown } from "lucide-react";
import { useTranslation } from "react-i18next";

import { ExternalClientBadge } from "@/components/business-units/external-client-badge";
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuLabel,
  DropdownMenuRadioGroup,
  DropdownMenuRadioItem,
  DropdownMenuSeparator,
  DropdownMenuTrigger,
} from "@/components/ui/dropdown-menu";
import { type MeBusinessUnit, useActiveBusinessUnit } from "@/lib/active-business-unit";

/**
 * Text that comes from the organization's data (a unit's name and country code), never from a
 * locale bundle: it is not translated by the browser, and the E2E string audit skips it.
 */
const USER_CONTENT = { "data-user-content": "", translate: "no" } as const;

const BOX_CLASSES =
  "border-sidebar-border text-sidebar-foreground flex h-9 w-full min-w-0 items-center gap-2 rounded-md border px-2 text-left text-sm group-data-[collapsible=icon]:size-8 group-data-[collapsible=icon]:justify-center group-data-[collapsible=icon]:px-0";

function UnitIcon() {
  return <Building2 size={16} strokeWidth={1.75} aria-hidden="true" className="text-muted-foreground shrink-0" />;
}

/** The unit's name and country code, hidden when the sidebar is collapsed to icons. */
function UnitSummary({ unit }: { unit: MeBusinessUnit }) {
  return (
    <span className="flex min-w-0 flex-1 items-center gap-2 group-data-[collapsible=icon]:hidden">
      <span data-testid="business-unit-current-name" className="truncate font-medium" {...USER_CONTENT}>
        {unit.name}
      </span>
      <span
        data-testid="business-unit-current-country"
        className="text-muted-foreground font-mono text-xs tabular-nums"
        {...USER_CONTENT}
      >
        {unit.country_code}
      </span>
    </span>
  );
}

/**
 * The business unit switcher in the sidebar header (spec §11 S5 AC 1). It lists the units of `Me`
 * that are not archived, marks external clients, and keeps the choice per user in `localStorage`.
 * A user with one unit sees it without a menu; a user with none sees that they have none.
 */
export function BusinessUnitSwitcher() {
  const { t } = useTranslation();
  const { unit, units, select } = useActiveBusinessUnit();

  if (!unit) {
    return (
      <div data-testid="business-unit-switcher" className={BOX_CLASSES}>
        <UnitIcon />
        <span className="text-muted-foreground truncate group-data-[collapsible=icon]:hidden">
          {t("shell.businessUnitSwitcher.none")}
        </span>
      </div>
    );
  }

  if (units.length === 1) {
    return (
      <div data-testid="business-unit-switcher" className={BOX_CLASSES}>
        <span className="sr-only">{t("shell.businessUnitSwitcher.label")}</span>
        <UnitIcon />
        <UnitSummary unit={unit} />
        {unit.is_external_client ? (
          <span className="group-data-[collapsible=icon]:hidden">
            <ExternalClientBadge testId="business-unit-current-external" />
          </span>
        ) : null}
      </div>
    );
  }

  return (
    <div data-testid="business-unit-switcher">
      <DropdownMenu>
        <DropdownMenuTrigger
          data-testid="business-unit-switcher-trigger"
          aria-label={t("shell.businessUnitSwitcher.trigger", { name: unit.name })}
          className={`${BOX_CLASSES} hover:bg-sidebar-accent hover:text-sidebar-accent-foreground focus-visible:ring-sidebar-ring data-[state=open]:bg-sidebar-accent outline-hidden focus-visible:ring-2`}
        >
          <UnitIcon />
          <UnitSummary unit={unit} />
          {unit.is_external_client ? (
            <span className="group-data-[collapsible=icon]:hidden">
              <ExternalClientBadge testId="business-unit-current-external" />
            </span>
          ) : null}
          <ChevronsUpDown
            size={16}
            strokeWidth={1.75}
            aria-hidden="true"
            className="text-muted-foreground shrink-0 group-data-[collapsible=icon]:hidden"
          />
        </DropdownMenuTrigger>
        <DropdownMenuContent align="start" side="bottom" className="w-72" data-testid="business-unit-menu">
          <DropdownMenuLabel className="text-muted-foreground text-xs font-normal">
            {t("shell.businessUnitSwitcher.menuLabel")}
          </DropdownMenuLabel>
          <DropdownMenuSeparator />
          <DropdownMenuRadioGroup value={unit.id} onValueChange={select}>
            {units.map((option) => (
              <DropdownMenuRadioItem
                key={option.id}
                value={option.id}
                data-testid={`business-unit-option-${option.id}`}
                className="gap-2"
              >
                <span className="truncate" {...USER_CONTENT}>
                  {option.name}
                </span>
                <span className="text-muted-foreground font-mono text-xs tabular-nums" {...USER_CONTENT}>
                  {option.country_code}
                </span>
                {option.is_external_client ? (
                  <span className="ml-auto">
                    <ExternalClientBadge testId={`business-unit-option-external-${option.id}`} />
                  </span>
                ) : null}
              </DropdownMenuRadioItem>
            ))}
          </DropdownMenuRadioGroup>
        </DropdownMenuContent>
      </DropdownMenu>
    </div>
  );
}
