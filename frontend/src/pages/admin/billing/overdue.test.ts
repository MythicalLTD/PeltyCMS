import { describe, expect, it } from "vitest";
import { lateFeeThresholds, overdueRunToastKey, parseDays } from "./Overdue";

describe("parseDays", () => {
  it("splits, trims and drops empties", () => {
    expect(parseDays("1, 7,14, ")).toEqual([1, 7, 14]);
    expect(parseDays("")).toEqual([]);
  });
  it("keeps invalid entries so the server rejects them", () => {
    expect(parseDays("1, x")[1]).toBeNaN();
  });
});

describe("lateFeeThresholds", () => {
  it("returns only the first fee when interval is off", () => {
    expect(lateFeeThresholds(3, 0, 90)).toEqual([3]);
    expect(lateFeeThresholds(3, 0, 2)).toEqual([]);
  });
  it("schedules recurring interest days after the first fee", () => {
    expect(lateFeeThresholds(3, 30, 33)).toEqual([3, 33]);
    expect(lateFeeThresholds(3, 30, 63)).toEqual([3, 33, 63]);
  });
});

describe("overdueRunToastKey", () => {
  it("uses the short copy when nothing was terminated or voided", () => {
    expect(overdueRunToastKey({ reminders: 1, late_fees: 2, suspended: 0 })).toEqual({
      key: "admin.overdue.ran",
      params: { reminders: 1, late_fees: 2, suspended: 0 },
    });
  });
  it("includes terminated and voided when present", () => {
    expect(overdueRunToastKey({ reminders: 0, late_fees: 0, suspended: 1, terminated: 2, voided: 3 })).toEqual({
      key: "admin.overdue.ran_extended",
      params: { reminders: 0, late_fees: 0, suspended: 1, terminated: 2, voided: 3 },
    });
  });
});
