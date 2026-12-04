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
 * Integer arithmetic only: the inputs are whole numbers, and every product stays far below 2^53.
 */

export const WEIGHT_TOTAL = 100;
/** A job has at most 20 criteria (spec §5.3). */
export const MAX_CRITERIA = 20;
/** Inputs are capped here, so every product stays an exact integer. */
export const MAX_WEIGHT_INPUT = 1_000_000;

/** The weights, normalized to whole numbers of at least 1 that sum to exactly 100. */
export function normalizeWeights(input: readonly number[]): number[] {
  if (input.length < 1 || input.length > MAX_CRITERIA) {
    throw new RangeError(`normalize 1 to ${MAX_CRITERIA} weights`);
  }
  if (!input.every((weight) => Number.isInteger(weight) && weight >= 0 && weight <= MAX_WEIGHT_INPUT)) {
    throw new RangeError(`weights are whole numbers from 0 to ${MAX_WEIGHT_INPUT}`);
  }
  const weights = input.every((weight) => weight === 0) ? input.map(() => 1) : input;
  const distinct = [...new Set(weights)].toSorted((a, b) => a - b);

  let threshold = 0;
  let remaining = 0;
  let outsideSum = 0;
  for (const candidate of distinct) {
    const small = weights.filter((weight) => weight < candidate).length;
    const sum = weights.filter((weight) => weight >= candidate).reduce((total, weight) => total + weight, 0);
    if ((WEIGHT_TOTAL - small) * candidate >= sum) {
      threshold = candidate;
      remaining = WEIGHT_TOTAL - small;
      outsideSum = sum;
      break;
    }
  }

  const out: number[] = [];
  const remainders: { remainder: number; position: number }[] = [];
  weights.forEach((weight, position) => {
    if (weight < threshold) {
      out.push(1);
    } else {
      const numerator = remaining * weight;
      out.push(Math.floor(numerator / outsideSum));
      remainders.push({ remainder: numerator % outsideSum, position });
    }
  });
  const missing = WEIGHT_TOTAL - out.reduce((total, value) => total + value, 0);
  remainders.sort((a, b) => b.remainder - a.remainder || a.position - b.position);
  for (const { position } of remainders.slice(0, missing)) {
    out[position] = (out[position] ?? 0) + 1;
  }
  return out;
}

/** The sum of the weights as the editor shows it: blank or invalid entries count as 0. */
export function weightTotal(weights: readonly number[]): number {
  return weights.reduce((total, weight) => total + (Number.isFinite(weight) ? weight : 0), 0);
}
