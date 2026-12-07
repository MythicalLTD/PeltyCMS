import { describe, expect, it } from "vitest";
import {
  INVOICE_GEN_DEFAULTS,
  invoiceGenDirty,
  parseInvoiceGenDay,
  validateInvoiceGen,
} from "@/lib/billing/invoiceGeneration";

describe("invoice generation settings", () => {
  it("accepts WHMCS-style defaults", () => {
    expect(validateInvoiceGen(INVOICE_GEN_DEFAULTS)).toBe(true);
  });

  it("rejects out-of-range days", () => {
    expect(
      validateInvoiceGen({
        ...INVOICE_GEN_DEFAULTS,
        days_before: 400,
      }),
    ).toBe(false);
  });

  it("detects dirty state", () => {
    const a = INVOICE_GEN_DEFAULTS;
    const b = { ...a, continuous: false };
    expect(invoiceGenDirty(a, b)).toBe(true);
    expect(invoiceGenDirty(a, a)).toBe(false);
  });

  it("parses numeric day fields", () => {
    expect(parseInvoiceGenDay("21", 7)).toBe(21);
    expect(parseInvoiceGenDay("  ", 7)).toBe(7);
    expect(parseInvoiceGenDay("bad", 14)).toBe(14);
  });
});