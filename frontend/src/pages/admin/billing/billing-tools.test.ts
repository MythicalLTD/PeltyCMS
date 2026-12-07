import { describe, expect, it } from "vitest";
import {
  cleanRules,
  groupQuotePreviewByRunDate,
  parseDays,
  quoteExpiryNoticeSchedule,
  toggle,
  type QuoteExpiryPreviewItem,
} from "./BillingTools";

describe("billing tools helpers", () => {
  it("parses reminder days", () => {
    expect(parseDays("7, 3,3 ; 0 x 61 1")).toEqual([1, 3, 7]);
    expect(parseDays("")).toEqual([]);
  });
  it("builds WHMCS quote expiry schedule badges", () => {
    expect(
      quoteExpiryNoticeSchedule({ first_notice_days: 7, second_notice_days: 0, third_notice_days: 1 }),
    ).toEqual([
      { notice: 1, days: 7 },
      { notice: 3, days: 1 },
    ]);
  });
  it("groups quote expiry preview by run date", () => {
    const items: QuoteExpiryPreviewItem[] = [
      {
        quote_id: "a",
        customer_id: "c",
        customer_email: "a@x",
        number: "Q-1",
        subject: "s",
        currency: "EUR",
        valid_until: "2026-12-20",
        days_left: 5,
        notice: 1,
        threshold_days: 7,
        run_date: "2026-12-10",
      },
      {
        quote_id: "b",
        customer_id: "c",
        customer_email: "b@x",
        number: "Q-2",
        subject: "s",
        currency: "EUR",
        valid_until: "2026-12-21",
        days_left: 3,
        notice: 2,
        threshold_days: 3,
        run_date: "2026-12-10",
      },
      {
        quote_id: "c",
        customer_id: "c",
        customer_email: "c@x",
        number: "Q-3",
        subject: "s",
        currency: "EUR",
        valid_until: "2026-12-22",
        days_left: 1,
        notice: 3,
        threshold_days: 1,
        run_date: "2026-12-11",
      },
    ];
    expect(groupQuotePreviewByRunDate(items).map((g) => [g.run_date, g.rows.length])).toEqual([
      ["2026-12-10", 2],
      ["2026-12-11", 1],
    ]);
  });
  it("toggles selection", () => {
    expect(toggle(["a"], "b", true)).toEqual(["a", "b"]);
    expect(toggle(["a", "b"], "a", false)).toEqual(["b"]);
    expect(toggle(["a"], "a", true)).toEqual(["a"]);
  });
  it("cleans rules", () => {
    const r = cleanRules({ auto_approve: true, require_paid: true, max_total: "  ", existing_clients_only: false, manual_product_ids: [" x ", ""], hold_fraud_review: true });
    expect(r.max_total).toBeNull();
    expect(r.manual_product_ids).toEqual(["x"]);
  });
});
