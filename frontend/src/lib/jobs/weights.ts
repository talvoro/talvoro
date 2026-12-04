/**
 * "Normalize to 100" (job requisitions spec §5.3): the editor's mirror of the API's
 * `normalize_weights`, with the same rule and the same results.
 *
 * - An all-zero input is treated as all ones.
 * - **Small weights.** For the smallest threshold `t` (taken from the inputs themselves) such that
 *   every input `w ≥ t` has a share `(100 − |S|) · w / W` of at least 1, where `S` is the inputs
 *   below `t` and `W` the sum of the others, each input in `S` gets 1.
 * - **Largest remainder.** Each other input gets the integer part of its share; the units still
 *   needed to reach 100 go one each to the largest fractional parts, ties by position.
 *
 * Exact integer arithmetic only, never floating point.
 */

export const WEIGHT_TOTAL = 100;
/** A job has at most 20 criteria (spec §5.3). */
export const MAX_CRITERIA = 20;
/** The largest weight the API's `normalize_weights` takes (`u32`); a larger typed value is capped here. */
export const MAX_WEIGHT_INPUT = 4_294_967_295;

/** The weights, normalized to whole numbers of at least 1 that sum to exactly 100. */
export function normalizeWeights(input: readonly number[]): number[] {
  if (input.length < 1 || input.length > MAX_CRITERIA) {
    throw new RangeError(`normalize 1 to ${MAX_CRITERIA} weights`);
  }
  if (!input.every((weight) => Number.isInteger(weight) && weight >= 0 && weight <= MAX_WEIGHT_INPUT)) {
    throw new RangeError(`weights are whole numbers from 0 to ${MAX_WEIGHT_INPUT}`);
  }
  // `bigint` keeps every product exact, as the API's `u64` arithmetic does.
  const total = BigInt(WEIGHT_TOTAL);
  const weights = (input.every((weight) => weight === 0) ? input.map(() => 1) : input).map(BigInt);
  const distinct = [...new Set(weights)].toSorted((a, b) => (a < b ? -1 : a > b ? 1 : 0));

  let threshold = 0n;
  let remaining = 0n;
  let outsideSum = 1n;
  for (const candidate of distinct) {
    const small = BigInt(weights.filter((weight) => weight < candidate).length);
    const sum = weights.filter((weight) => weight >= candidate).reduce((acc, weight) => acc + weight, 0n);
    if ((total - small) * candidate >= sum) {
      threshold = candidate;
      remaining = total - small;
      outsideSum = sum;
      break;
    }
  }

  const out: bigint[] = [];
  const remainders: { remainder: bigint; position: number }[] = [];
  weights.forEach((weight, position) => {
    if (weight < threshold) {
      out.push(1n);
    } else {
      const numerator = remaining * weight;
      out.push(numerator / outsideSum);
      remainders.push({ remainder: numerator % outsideSum, position });
    }
  });
  const missing = Number(total - out.reduce((acc, value) => acc + value, 0n));
  remainders.sort((a, b) => (a.remainder > b.remainder ? -1 : a.remainder < b.remainder ? 1 : a.position - b.position));
  for (const { position } of remainders.slice(0, missing)) {
    out[position] = (out[position] ?? 0n) + 1n;
  }
  return out.map(Number);
}

/**
 * A weight as typed: a whole number, with any surrounding spaces; one above the API's `u32` range
 * is capped there. Anything else (blank, a sign, decimals) is `null`. The editor's range check, its
 * live total, and "Normalize to 100" all read weights through this one parser.
 */
export function parseWeight(value: string): number | null {
  const typed = value.trim();
  if (!/^\d+$/.test(typed)) {
    return null;
  }
  const weight = BigInt(typed);
  return Number(weight < BigInt(MAX_WEIGHT_INPUT) ? weight : BigInt(MAX_WEIGHT_INPUT));
}

/** The sum of the weights as the editor shows it: a blank or invalid entry (`null`) counts as 0. */
export function weightTotal(weights: readonly (number | null)[]): number {
  return weights.reduce<number>((total, weight) => total + (weight ?? 0), 0);
}
