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
import { groupPreviewByRunDate, parseDays, type ReminderPreviewItem } from "./Overdue";
function previewItem(run_date: string, threshold_days: number): ReminderPreviewItem {
  return {
    invoice_id: "i1",
    customer_id: "c1",
    customer_email: "a@example.test",
    number: "1001",
    balance: "10.00",
    currency: "EUR",
    due_date: "2026-01-01",
    days_overdue: threshold_days,
    run_date,
    threshold_days,
    skipped_opt_out: false,
  };
}
describe("groupPreviewByRunDate", () => {
  it("groups rows by run_date in encounter order", () => {
    const grouped = groupPreviewByRunDate([
      previewItem("2026-01-08", 7),
      previewItem("2026-01-02", 1),
      previewItem("2026-01-08", 14),
    expect(grouped.map((g) => g.run_date)).toEqual(["2026-01-08", "2026-01-02"]);
    expect(grouped[0]?.rows).toHaveLength(2);
    expect(grouped[1]?.rows).toHaveLength(1);
  it("returns empty for no items", () => {
    expect(groupPreviewByRunDate([])).toEqual([]);
import { groupPreviewByRunDate, overdueNoticeSchedule, parseDays, type ReminderPreviewItem } from "./Overdue";
    notice: threshold_days <= 1 ? 1 : 2,
import { lateFeeThresholds, overdueRunToastKey, parseDays } from "./Overdue";
describe("overdueRunToastKey", () => {
  it("uses the short copy when nothing was terminated or voided", () => {
    expect(overdueRunToastKey({ reminders: 1, late_fees: 2, suspended: 0 })).toEqual({
      key: "admin.overdue.ran",
      params: { reminders: 1, late_fees: 2, suspended: 0 },
    });
  it("includes terminated and voided when present", () => {
    expect(overdueRunToastKey({ reminders: 0, late_fees: 0, suspended: 1, terminated: 2, voided: 3 })).toEqual({
      key: "admin.overdue.ran_extended",
      params: { reminders: 0, late_fees: 0, suspended: 1, terminated: 2, voided: 3 },
    });
