import { describe, expect, it } from "vitest";
import { duration, effectiveRate, formatAmount, parseMinutes, progress, unbilledAmount, unbilledMinutes } from "./projects";

describe("projects helpers", () => {
  it("formats durations", () => { expect(duration(127)).toBe("2h 07m"); expect(duration(0)).toBe("0h 00m"); });
  it("computes progress", () => { expect(progress(1, 3)).toBe(33); expect(progress(0, 0)).toBe(0); });
  it("parses minutes", () => {
    expect(parseMinutes("1:30")).toBe(90);
    expect(parseMinutes("1.5h")).toBe(90);
    expect(parseMinutes("45")).toBe(45);
    expect(parseMinutes("0")).toBeNull();
    expect(parseMinutes("25:00")).toBeNull();
    expect(parseMinutes("abc")).toBeNull();
  });
  it("sums unbilled billable time", () => {
    const base = { task_id: null, note: "", spent_on: "2026-01-01", user: null, hourly_rate: "0.00" };
    expect(unbilledMinutes([{ ...base, id: "a", minutes: 30, billable: true, invoice_id: null }, { ...base, id: "b", minutes: 20, billable: false, invoice_id: null }, { ...base, id: "c", minutes: 10, billable: true, invoice_id: "x" }])).toBe(30);
  });
  it("resolves effective rates and estimates", () => {
    expect(effectiveRate("100.00", "50.00")).toBe(100);
    expect(effectiveRate("0.00", "50.00")).toBe(50);
    expect(effectiveRate(undefined, "0")).toBe(0);
    const base = { task_id: null, note: "", spent_on: "2026-01-01", user: null };
    // 90m @ 100 + 30m @ project 50 = 150 + 25.
    const rows = [
      { ...base, id: "a", minutes: 90, billable: true, hourly_rate: "100.00", invoice_id: null },
      { ...base, id: "b", minutes: 30, billable: true, hourly_rate: "0.00", invoice_id: null },
      { ...base, id: "c", minutes: 15, billable: false, hourly_rate: "0.00", invoice_id: null },
    ];
    expect(unbilledAmount(rows, "50.00")).toBeCloseTo(175, 5);
    expect(unbilledAmount(rows, "0.00", "40.00")).toBeCloseTo(170, 5);
    expect(formatAmount(80.833)).toBe("80.83");
    expect(formatAmount(0)).toBe("0.00");
  });
});
