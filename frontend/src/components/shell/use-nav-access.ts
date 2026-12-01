import { canAccess, type PageAccess, useMe } from "@/lib/access";
import { useActiveBusinessUnit } from "@/lib/active-business-unit";

/**
 * Whether the signed-in user may open a page that needs `access` (spec §11 S5 AC 5): organization
 * permissions from `Me`, and unit permissions in the active business unit.
 */
export function useCanAccess(): (access: PageAccess | undefined) => boolean {
  const me = useMe();
  const { unit } = useActiveBusinessUnit();
  return (access) => canAccess(me, unit?.id, access);
}
