import { describe, expect, it } from "vitest";
import { canSubmit, EMPTY_FORM, orderedEntities, requestBody, totals } from "./storeImport";

describe("store import helpers", () => {
  it("needs a key or a file before previewing", () => {
    expect(canSubmit(EMPTY_FORM)).toBe(false);
    expect(canSubmit({ ...EMPTY_FORM, publicToken: " abc " })).toBe(true);
    expect(canSubmit({ ...EMPTY_FORM, source: "craftingstore", secret: "x" })).toBe(false);
    expect(canSubmit({ ...EMPTY_FORM, source: "craftingstore", token: "t" })).toBe(true);
    expect(canSubmit({ ...EMPTY_FORM, mode: "file", secret: "x" })).toBe(false);
    expect(canSubmit({ ...EMPTY_FORM, mode: "file", json: "{}" })).toBe(true);
  });

  it("sends only the fields that apply", () => {
    expect(requestBody({ ...EMPTY_FORM, secret: " s ", token: "ignored" })).toEqual({ source: "tebex", include_payments: true, secret: "s" });
    expect(requestBody({ ...EMPTY_FORM, source: "craftingstore", token: "t", includePayments: false })).toEqual({ source: "craftingstore", include_payments: false, token: "t" });
    expect(requestBody({ ...EMPTY_FORM, mode: "file", json: "{}", secret: "s" })).toEqual({ source: "tebex", include_payments: true, json: "{}" });
  });

  it("orders report rows and sums them", () => {
    const e = { payments: { created: 2, skipped_existing: 0 }, zeta: { created: 1, skipped_existing: 1 }, products: { created: 3, skipped_existing: 1 } };
    expect(orderedEntities(e).map(([k]) => k)).toEqual(["products", "payments", "zeta"]);
    expect(totals(e)).toEqual({ created: 6, skipped_existing: 2 });
  });
});
