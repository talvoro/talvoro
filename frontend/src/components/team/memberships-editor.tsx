import { useTranslation } from "react-i18next";

import { ExternalClientBadge } from "@/components/business-units/external-client-badge";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import type { Me } from "@/lib/session";
import { assignableUnitRoles, type MeBusinessUnit, type Membership, type UnitRole } from "@/lib/team";

/** A unit's name and country code: the organization's data, not app copy. */
const USER_CONTENT = { "data-user-content": "", translate: "no" } as const;

/** The select value for "no access in this unit"; Radix selects cannot hold an empty value. */
const NO_ACCESS = "none";

/**
 * One business unit role per unit for a `member` (spec §5.4): every unit the signed-in user can
 * read and that is not archived, each with "No access" or a role. `client_reviewer` is offered
 * only in an external-client unit of the Enterprise build (`assignableUnitRoles`).
 */
export function MembershipsEditor({
  units,
  edition,
  value,
  onChange,
  describedBy,
}: {
  units: readonly MeBusinessUnit[];
  edition: Me["edition"] | undefined;
  value: readonly Membership[];
  onChange: (memberships: Membership[]) => void;
  describedBy?: string;
}) {
  const { t } = useTranslation();

  if (units.length === 0) {
    return (
      <p data-testid="memberships-none" className="text-muted-foreground text-sm">
        {t("settings.team.memberships.noUnits")}
      </p>
    );
  }

  const roleIn = (unitId: string) => value.find((membership) => membership.business_unit_id === unitId)?.role;
  const setRole = (unitId: string, role: UnitRole | null) => {
    const others = value.filter((membership) => membership.business_unit_id !== unitId);
    onChange(role ? [...others, { business_unit_id: unitId, role }] : others);
  };

  return (
    <ul
      data-testid="memberships-editor"
      aria-describedby={describedBy}
      className="divide-border divide-y rounded-md border"
    >
      {units.map((unit) => {
        return (
          <li
            key={unit.id}
            data-testid={`membership-${unit.id}`}
            className="flex items-center justify-between gap-3 px-3 py-2"
          >
            <span className="flex min-w-0 flex-1 items-center gap-2 text-sm">
              <span className="truncate font-medium" data-testid="membership-unit-name" {...USER_CONTENT}>
                {unit.name}
              </span>
              <span className="text-muted-foreground font-mono text-xs tabular-nums" {...USER_CONTENT}>
                {unit.country_code}
              </span>
              {unit.is_external_client ? <ExternalClientBadge /> : null}
            </span>
            <Select
              value={roleIn(unit.id) ?? NO_ACCESS}
              onValueChange={(selected) => setRole(unit.id, selected === NO_ACCESS ? null : (selected as UnitRole))}
            >
              <SelectTrigger
                size="sm"
                className="w-44 shrink-0"
                aria-label={t("settings.team.memberships.roleIn", { name: unit.name })}
                data-testid={`membership-role-${unit.id}`}
              >
                <SelectValue />
              </SelectTrigger>
              <SelectContent position="popper" data-testid={`membership-options-${unit.id}`}>
                <SelectItem value={NO_ACCESS} data-testid={`membership-option-${unit.id}-none`}>
                  {t("settings.team.memberships.noAccess")}
                </SelectItem>
                {assignableUnitRoles(edition, unit).map((role) => (
                  <SelectItem key={role} value={role} data-testid={`membership-option-${unit.id}-${role}`}>
                    {t(`settings.roles.roleNames.${role}`)}
                  </SelectItem>
                ))}
              </SelectContent>
            </Select>
          </li>
        );
      })}
    </ul>
  );
}
