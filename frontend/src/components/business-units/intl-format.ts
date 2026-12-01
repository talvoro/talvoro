import type { DistanceUnit } from "@/lib/business-units";

/** The currency's name in `locale`, from `Intl` (CLDR), such as "Brazilian Real" for `BRL`. */
export function currencyDisplayName(locale: string, currencyCode: string): string {
  try {
    return new Intl.DisplayNames([locale], { type: "currency", fallback: "code" }).of(currencyCode) ?? currencyCode;
  } catch {
    // Not a well-formed currency code: show it as it is.
    return currencyCode;
  }
}

const INTL_UNITS: Record<DistanceUnit, "kilometer" | "mile"> = { km: "kilometer", mi: "mile" };

/** The distance unit's plural name in `locale`, from `Intl` (CLDR), such as "kilometers". */
export function distanceUnitDisplayName(locale: string, unit: DistanceUnit): string {
  const parts = new Intl.NumberFormat(locale, {
    style: "unit",
    unit: INTL_UNITS[unit],
    unitDisplay: "long",
  }).formatToParts(2);
  return parts.find((part) => part.type === "unit")?.value ?? unit;
}
