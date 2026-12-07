import { describe, expect, it } from "vitest";
import { overdueNoticeSchedule, parseDays } from "./Overdue";

describe("parseDays", () => {
  it("splits, trims and drops empties", () => {
    expect(parseDays("1, 7,14, ")).toEqual([1, 7, 14]);
    expect(parseDays("")).toEqual([]);
  });
  it("keeps invalid entries so the server rejects them", () => {
    expect(parseDays("1, x")[1]).toBeNaN();
  });
});

describe("overdueNoticeSchedule", () => {
  it("omits disabled notices and keeps WHMCS order", () => {
    expect(
      overdueNoticeSchedule({
        first_overdue_days: 1,
        second_overdue_days: 0,
        third_overdue_days: 14,
      }),
    ).toEqual([
      { notice: 1, days: 1 },
      { notice: 3, days: 14 },
    ]);
  });
});
import { lateFeeThresholds, parseDays } from "./Overdue";
describe("lateFeeThresholds", () => {
  it("returns only the first fee when interval is off", () => {
    expect(lateFeeThresholds(3, 0, 90)).toEqual([3]);
    expect(lateFeeThresholds(3, 0, 2)).toEqual([]);
  it("schedules recurring interest days after the first fee", () => {
    expect(lateFeeThresholds(3, 30, 33)).toEqual([3, 33]);
    expect(lateFeeThresholds(3, 30, 63)).toEqual([3, 33, 63]);
