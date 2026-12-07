import { describe, expect, it } from "vitest";
import {
  draftFromMetric, metricPayload, periodEstimate, periodVariant, sampleSummary, showUsageDialog, trimDecimal, usageInvoiceHref, validQuantity,
  type UsageLine, type UsageMetric,
} from "./usage";

const base = { product_id: "p", key: "bandwidth_gb", name: "Bandwidth", unit: "GB", unit_price: "0.01234567", included_quantity: "", active: true, source_key: "", source_divisor: "1", aggregate: "sum" as const };
describe("usage", () => {
  it("builds metric payloads", () => {
    expect(metricPayload(base)?.included_quantity).toBe("0");
    expect(metricPayload({ ...base, key: "Bad-Key" })).toBeNull();
    expect(metricPayload({ ...base, unit_price: "0.123456789" })).toBeNull();
    expect(metricPayload({ ...base, product_id: "" })).toBeNull();
    expect(metricPayload({ ...base, source_key: "bw.gb", source_divisor: "1024", aggregate: "max" })).toMatchObject({ source_key: "bw.gb", source_divisor: "1024", aggregate: "max" });
    expect(metricPayload({ ...base, source_key: "a b" })).toBeNull();
    expect(metricPayload({ ...base, source_key: "a..b" })).toBeNull();
    expect(metricPayload({ ...base, source_divisor: "0" })).toBeNull();
    expect(metricPayload({ ...base, source_divisor: "" })?.source_divisor).toBe("1");
  });
  it("validates quantities", () => {
    expect(validQuantity("1.5")).toBe(true);
    expect(validQuantity("0")).toBe(false);
    expect(validQuantity("1.1234567")).toBe(false);
    expect(validQuantity("-1")).toBe(false);
  });
  it("trims decimals", () => {
    expect(trimDecimal("1.500000")).toBe("1.5");
    expect(trimDecimal("2.000")).toBe("2");
    expect(trimDecimal("10")).toBe("10");
  });
  it("sums period estimates and maps status variants", () => {
    const lines: UsageLine[] = [
      { key: "bw", name: "BW", unit: "GB", quantity: "12", included: "10", billable: "2", unit_price: "0.5", charge: "1.00" },
      { key: "cpu", name: "CPU", unit: "h", quantity: "1", included: "0", billable: "1", unit_price: "0.25", charge: "0.25" },
    ];
    expect(periodEstimate(lines)).toBe(1.25);
    expect(periodEstimate([])).toBe(0);
    expect(periodVariant("open")).toBe("default");
    expect(periodVariant("billed")).toBe("secondary");
    expect(periodVariant("closed")).toBe("outline");
  });
  it("shows usage dialog for admins or metered services only", () => {
    expect(showUsageDialog(true, false)).toBe(true);
    expect(showUsageDialog(false, true)).toBe(true);
    expect(showUsageDialog(false, false)).toBe(false);
    expect(showUsageDialog(undefined, undefined)).toBe(false);
  });
  it("builds edit drafts and invoice hrefs", () => {
    const m: UsageMetric = {
      id: "1", product_id: "p", key: "bw", name: "Bandwidth", unit: "GB",
      unit_price: "0.500000", included_quantity: "10.000000", active: true,
      source_key: "disk_mb", source_divisor: "1024.000000", aggregate: "max",
    };
    expect(draftFromMetric(m)).toMatchObject({ unit_price: "0.5", included_quantity: "10", source_divisor: "1024", aggregate: "max" });
    expect(usageInvoiceHref(true, "inv")).toBe("/admin/invoices/inv");
    expect(usageInvoiceHref(false, "inv")).toBe("/invoices/inv");
    expect(usageInvoiceHref(true, null)).toBeNull();
  });
  it("normalizes sample results", () => {
    expect(sampleSummary({ recorded: 2, services: 3, unavailable: 1 })).toEqual({ recorded: 2, services: 3, unavailable: 1 });
    expect(sampleSummary({ recorded: 4 })).toEqual({ recorded: 4, services: 0, unavailable: 0 });
  });
});
