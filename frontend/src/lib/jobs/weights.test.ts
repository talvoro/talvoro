import { describe, expect, it } from "vitest";

import { MAX_WEIGHT_INPUT, normalizeWeights, parseWeight, weightTotal } from "./weights";

/** A small deterministic generator, so the property checks are the same on every run. */
function* lists(count: number): Generator<number[]> {
  let seed = 0x5eed;
  const next = () => {
    seed = (seed * 1_103_515_245 + 12_345) % 2_147_483_648;
    return seed;
  };
  for (let index = 0; index < count; index += 1) {
    const length = 1 + (next() % 20);
    const scale = [1, 10, 100, 10_000][next() % 4] ?? 1;
    yield Array.from({ length }, () => next() % (scale + 1));
  }
}

describe("normalizeWeights (spec §5.3)", () => {
  it("gives the five examples of the spec", () => {
    expect(normalizeWeights([50, 30, 30])).toEqual([46, 27, 27]);
    expect(normalizeWeights([1, 1, 1])).toEqual([34, 33, 33]);
    expect(normalizeWeights([1, 10_000])).toEqual([1, 99]);
    expect(normalizeWeights([0, 0])).toEqual([50, 50]);
    expect(normalizeWeights([10, 90])).toEqual([10, 90]);
  });

  it("matches the API's edge cases", () => {
    expect(normalizeWeights([0])).toEqual([100]);
    expect(normalizeWeights([7])).toEqual([100]);
    expect(normalizeWeights([0, 5])).toEqual([1, 99]);
    expect(normalizeWeights(Array(20).fill(MAX_WEIGHT_INPUT))).toEqual(Array(20).fill(5));
    expect(normalizeWeights([...Array(19).fill(1), 10_000])).toEqual([...Array(19).fill(1), 81]);
    expect(normalizeWeights([0, MAX_WEIGHT_INPUT])).toEqual([1, 99]);
    // Large weights keep their proportions: no cap below the API's `u32`.
    expect(normalizeWeights([2_000_000, 1_000_000])).toEqual([67, 33]);
  });

  it("holds the properties of the API's proptest for generated lists", () => {
    for (const input of lists(2_000)) {
      const output = normalizeWeights(input);
      expect(output).toHaveLength(input.length);
      expect(output.every((value) => Number.isInteger(value) && value >= 1)).toBe(true);
      expect(weightTotal(output)).toBe(100);
      for (let a = 0; a < input.length; a += 1) {
        for (let b = 0; b < input.length; b += 1) {
          const [wa = 0, wb = 0, oa = 0, ob = 0] = [input[a], input[b], output[a], output[b]];
          if (wa > wb) {
            expect(oa).toBeGreaterThanOrEqual(ob);
          }
          if (wa === wb) {
            expect(Math.abs(oa - ob)).toBeLessThanOrEqual(1);
          }
        }
      }
      expect(normalizeWeights(input)).toEqual(output);
      // An already-normalized list comes back unchanged.
      expect(normalizeWeights(output)).toEqual(output);
    }
  });

  it("refuses an empty list, more than 20 weights, and anything but whole numbers in range", () => {
    expect(() => normalizeWeights([])).toThrow(RangeError);
    expect(() => normalizeWeights(Array(21).fill(1))).toThrow(RangeError);
    expect(() => normalizeWeights([1.5])).toThrow(RangeError);
    expect(() => normalizeWeights([-1])).toThrow(RangeError);
    expect(() => normalizeWeights([MAX_WEIGHT_INPUT + 1])).toThrow(RangeError);
  });
});

describe("parseWeight", () => {
  it("reads a typed whole number, and caps one above the API's range", () => {
    expect(parseWeight("50")).toBe(50);
    expect(parseWeight(" 7 ")).toBe(7);
    expect(parseWeight("0")).toBe(0);
    expect(parseWeight("1000")).toBe(1000);
    expect(parseWeight(String(MAX_WEIGHT_INPUT))).toBe(MAX_WEIGHT_INPUT);
    expect(parseWeight("99999999999999999999")).toBe(MAX_WEIGHT_INPUT);
  });

  it("refuses anything that is not a whole number", () => {
    for (const input of ["", " ", "-1", "+1", "1.5", "1,5", "1e3", "abc"]) {
      expect(parseWeight(input)).toBeNull();
    }
  });
});

describe("weightTotal", () => {
  it("adds the weights and counts a blank entry as 0", () => {
    expect(weightTotal([50, 30, 30])).toBe(110);
    expect(weightTotal([50, null])).toBe(50);
    expect(weightTotal(["50", "", "x", "30"].map(parseWeight))).toBe(80);
    expect(weightTotal([])).toBe(0);
  });
});
