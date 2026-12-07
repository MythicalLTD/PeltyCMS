import { describe, expect, it } from "vitest";
import {
  adjustPayload,
  applicable,
  applyCreditBody,
  cmpDec,
  creditIn,
  creditKindLabel,
  isAdjustment,
  isApplyAmount,
  isPositiveAmount,
  isReason,
  pdfUrl,
} from "./credit";

function labelT(k: string): string {
  return k === "credit.kind.applied" ? "Applied to invoice" : k;
}

describe("credit helpers", () => {
  it("compares decimals exactly", () => {
    expect(cmpDec("10.00", "10")).toBe(0);
    expect(cmpDec("0.1", "0.10000000000000000001")).toBe(-1);
    expect(cmpDec("100", "99.99")).toBe(1);
    expect(cmpDec("-1", "0")).toBe(-1);
    expect(cmpDec("-2", "-1.5")).toBe(-1);
    expect(cmpDec("-0.00", "0")).toBe(0);
    expect(() => cmpDec("abc", "1")).toThrow("not a decimal");
  });
  it("finds balance per currency", () => {
    const s = { balances: [{ currency: "EUR", amount: "12.50" }], entries: [] };
    expect(creditIn(s, "EUR")).toBe("12.50");
    expect(creditIn(s, "USD")).toBe("0");
    expect(creditIn(undefined, "EUR")).toBe("0");
  });
  it("applies min(credit, balance)", () => {
    expect(applicable("12.50", "100.00")).toBe("12.50");
    expect(applicable("50", "30.00")).toBe("30.00");
    expect(applicable("0", "30")).toBe("0");
    expect(applicable("5", "0.00")).toBe("0");
  });
  it("validates adjustments", () => {
    expect(isAdjustment("5")).toBe(true);
    expect(isAdjustment("-2.25")).toBe(true);
    expect(isAdjustment("0.00")).toBe(false);
    expect(isAdjustment("1.001")).toBe(false);
    expect(isAdjustment("1.001", 3)).toBe(true);
    expect(isAdjustment("1e3")).toBe(false);
  });
  it("validates WHMCS-style add/remove amounts and reasons", () => {
    expect(isPositiveAmount("10.00")).toBe(true);
    expect(isPositiveAmount("-1")).toBe(false);
    expect(isPositiveAmount("0")).toBe(false);
    expect(isPositiveAmount("1.001")).toBe(false);
    expect(isReason("goodwill")).toBe(true);
    expect(isReason("   ")).toBe(false);
    expect(isReason("x".repeat(501))).toBe(false);
    expect(adjustPayload("eur", "10.00", "remove", " clawback ")).toEqual({
      currency: "EUR",
      amount: "10.00",
      action: "remove",
      note: "clawback",
    });
  });
  it("builds apply-credit bodies and validates partial amounts", () => {
    expect(applyCreditBody("")).toEqual({});
    expect(applyCreditBody(" 7.50 ")).toEqual({ amount: "7.50" });
    expect(isApplyAmount("", "20")).toBe(true);
    expect(isApplyAmount("7.50", "20")).toBe(true);
    expect(isApplyAmount("25", "20")).toBe(false);
    expect(isApplyAmount("-1", "20")).toBe(false);
  });
  it("labels ledger rows from reason or kind", () => {
    expect(creditKindLabel("applied", "goodwill", labelT)).toBe("goodwill");
    expect(creditKindLabel("applied", "  ", labelT)).toBe("Applied to invoice");
    expect(creditKindLabel("mystery", "", labelT)).toBe("mystery");
  });
  it("builds pdf urls", () => {
    expect(pdfUrl("client", "abc")).toBe("/api/v1/client/invoices/abc/pdf");
  });
});
    expect(applyCreditBody("  ")).toEqual({});
    expect(isApplyAmount("20.00", "20")).toBe(true);
    expect(isApplyAmount("1.001", "20")).toBe(false);
import { applicable, applyCreditDefault, cmpDec, creditIn, isAdjustment, pdfUrl } from "./credit";
  it("defaults apply-credit from preference and balances", () => {
    expect(applyCreditDefault("10", "5", true)).toBe(true);
    expect(applyCreditDefault("10", "5", false)).toBe(false);
    expect(applyCreditDefault("0", "5", true)).toBe(false);
    expect(applyCreditDefault("10", "0", true)).toBe(false);
  applyCreditDefault,
function labelTCode(k: string) {
  it("defaults pay-path apply-credit from preference and balances", () => {
    expect(creditKindLabel("applied", "goodwill", labelTCode)).toBe("goodwill");
    expect(creditKindLabel("applied", "  ", labelTCode)).toBe("Applied to invoice");
    expect(creditKindLabel("mystery", "", labelTCode)).toBe("mystery");
