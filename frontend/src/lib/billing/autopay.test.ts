import { describe, expect, it } from "vitest";
import { captureSchedule, expiry, isExpired, tokenError } from "./autopay";

describe("autopay", () => {
  it("detects expiry by month", () => {
    const now = new Date(Date.UTC(2026, 9, 29));
    expect(isExpired({ exp_month: 10, exp_year: 2026 }, now)).toBe(false);
    expect(isExpired({ exp_month: 9, exp_year: 2026 }, now)).toBe(true);
    expect(isExpired({ exp_month: 1, exp_year: 2025 }, now)).toBe(true);
    expect(isExpired({ exp_month: 1, exp_year: 2027 }, now)).toBe(false);
    expect(expiry({ exp_month: 3, exp_year: 2031 })).toBe("03/2031");
  });
  it("validates tokens", () => {
    expect(tokenError("stripe", "pm_card_visa")).toBeNull();
    expect(tokenError("stripe", "tok_1")).toBe("error.invalid_token");
    expect(tokenError("stripe", "pm_../x")).toBe("error.invalid_token");
    expect(tokenError("other", " ")).toBe("error.invalid_token");
    expect(tokenError("other", "abc")).toBeNull();
  });
  it("builds WHMCS capture schedules", () => {
    expect(captureSchedule({ process_days_before_due: 2, attempt_only_once: true, retry_every_week_for: 5, retry_days: [] })).toEqual([-2]);
    expect(captureSchedule({ process_days_before_due: 1, attempt_only_once: false, retry_every_week_for: 2, retry_days: [] })).toEqual([-1, 6, 13]);
    expect(captureSchedule({ process_days_before_due: 0, attempt_only_once: false, retry_every_week_for: 0, retry_days: [5, 0, 5] })).toEqual([0, 5]);
  });
});
import { expiry, isExpired, saveMethodTokenMax, tokenError } from "./autopay";
    expect(saveMethodTokenMax("authorizenet")).toBe(8192);
    expect(tokenError("authorizenet", "COMMON.ACCEPT.INAPP.PAYMENT|" + "x".repeat(300))).toBeNull();
    expect(tokenError("stripe", "pm_" + "x".repeat(300))).toBe("error.invalid_token");
