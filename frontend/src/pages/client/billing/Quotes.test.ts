import { describe, expect, it } from "vitest";
import { quoteCheckoutPath, quoteExpired } from "./Quotes";

describe("quoteExpired", () => {
  it("only marks sent quotes past valid_until", () => {
    const past = "2020-01-01T00:00:00Z";
    const future = "2099-01-01T00:00:00Z";
    expect(quoteExpired({ status: "sent", valid_until: past })).toBe(true);
    expect(quoteExpired({ status: "sent", valid_until: future })).toBe(false);
    expect(quoteExpired({ status: "accepted", valid_until: past })).toBe(false);
    expect(quoteExpired({ status: "draft", valid_until: past })).toBe(false);
  });
});

describe("quoteCheckoutPath", () => {
  it("routes accepted quotes to the invoice pay page", () => {
    expect(quoteCheckoutPath("abc-123")).toBe("/invoices/abc-123/pay");
  });
});
