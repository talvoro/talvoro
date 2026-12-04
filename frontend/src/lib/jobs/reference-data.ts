/**
 * The committed reference data a job's money and location use (job requisitions spec §5.5): the
 * ISO 4217 currencies with their minor unit exponent, and the ISO 3166-2 subdivisions of the
 * countries whose pack uses them. The API validates against the same files, imported here at build
 * time, so the editor and the API never disagree on an exponent or a code.
 */
import brSubdivisions from "../../../../crates/ats-core/src/country_packs/br/subdivisions.tsv?raw";
import currencyTable from "../../../../crates/ats-core/src/country_packs/currencies.tsv?raw";
import euSubdivisions from "../../../../crates/ats-core/src/country_packs/eu/subdivisions.tsv?raw";
import usSubdivisions from "../../../../crates/ats-core/src/country_packs/us/subdivisions.tsv?raw";

/** The data lines of a committed table: no comment, no blank line, columns split on tabs. */
export function tableRows(source: string): string[][] {
  return source
    .split("\n")
    .map((line) => line.trim())
    .filter((line) => line !== "" && !line.startsWith("#"))
    .map((line) => line.split("\t"));
}

/** ISO 4217 code to minor unit exponent: 2 for `BRL`, 0 for `JPY`, 3 for `KWD`. */
export const CURRENCY_EXPONENTS: ReadonlyMap<string, number> = new Map(
  tableRows(currencyTable).map(([code = "", exponent = ""]) => [code, Number.parseInt(exponent, 10)]),
);

/** Every currency code of the table, in alphabetical order. */
export const CURRENCY_CODES: readonly string[] = [...CURRENCY_EXPONENTS.keys()].toSorted();

/** The minor unit exponent of `currency`, or `undefined` for a code the table does not list. */
export function currencyExponent(currency: string): number | undefined {
  return CURRENCY_EXPONENTS.get(currency);
}

const SUBDIVISION_CODES: readonly string[] = [brSubdivisions, euSubdivisions, usSubdivisions].flatMap((source) =>
  tableRows(source).map(([code = ""]) => code),
);

/**
 * The subdivision codes of a country (`US-CO` for `US`), in table order; empty for a country whose
 * pack lists none.
 */
export function subdivisionsOf(countryCode: string): string[] {
  const prefix = `${countryCode}-`;
  return SUBDIVISION_CODES.filter((code) => code.startsWith(prefix));
}
