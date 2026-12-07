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
