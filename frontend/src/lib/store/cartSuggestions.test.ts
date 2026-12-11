import { describe, expect, it } from "vitest";
import { cartSuggestions } from "./cart";
import { agoBucket } from "@/lib/storefront";

describe("cart suggestions", () => {
  it("merges cross-sells in cart order, skipping duplicates and cart items", () => {
    const recs = [{ upsell: ["u"], cross_sell: ["b", "c"] }, undefined, { upsell: [], cross_sell: ["c", "a", "d", "e"] }];
    expect(cartSuggestions(recs, [{ product_id: "a" }, { product_id: "x" }])).toEqual(["b", "c", "d"]);
    expect(cartSuggestions(recs, [{ product_id: "a" }], 10)).toEqual(["b", "c", "d", "e"]);
    expect(cartSuggestions([], [{ product_id: "a" }])).toEqual([]);
  });
});

describe("purchase pop-up age", () => {
  const now = Date.parse("2026-12-11T18:00:00Z");
  it("buckets the purchase time", () => {
    expect(agoBucket("2026-12-11T17:59:40Z", now)).toEqual({ unit: "now", n: 0 });
    expect(agoBucket("2026-12-11T17:45:00Z", now)).toEqual({ unit: "minutes", n: 15 });
    expect(agoBucket("2026-12-11T13:00:00Z", now)).toEqual({ unit: "hours", n: 5 });
    expect(agoBucket("2026-12-08T18:00:00Z", now)).toEqual({ unit: "days", n: 3 });
    expect(agoBucket("not a date", now)).toEqual({ unit: "now", n: 0 });
    // Clock skew (purchase "in the future") reads as just now.
    expect(agoBucket("2026-12-11T18:05:00Z", now)).toEqual({ unit: "now", n: 0 });
  });
});
