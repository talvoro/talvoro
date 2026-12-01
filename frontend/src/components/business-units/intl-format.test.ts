import { describe, expect, it } from "vitest";

import { currencyDisplayName, distanceUnitDisplayName } from "./intl-format";

describe("Intl formatting of a unit's regional settings", () => {
  it("names currencies in the locale, and keeps an unknown or malformed code as it is", () => {
    expect(currencyDisplayName("en-US", "BRL")).toBe(new Intl.DisplayNames(["en-US"], { type: "currency" }).of("BRL"));
    expect(currencyDisplayName("pt-BR", "USD")).toBe(new Intl.DisplayNames(["pt-BR"], { type: "currency" }).of("USD"));
    expect(currencyDisplayName("en-US", "BRL")).not.toBe(currencyDisplayName("pt-BR", "BRL"));
    expect(currencyDisplayName("en-US", "not a code")).toBe("not a code");
  });

  it("names distance units in the locale", () => {
    expect(distanceUnitDisplayName("en-US", "km")).toBe("kilometers");
    expect(distanceUnitDisplayName("en-US", "mi")).toBe("miles");
    expect(distanceUnitDisplayName("pt-BR", "km")).not.toBe("kilometers");
  });
});
