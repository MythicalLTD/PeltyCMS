import { describe, expect, it } from "vitest";
import { isOpenFraudReview, parseFraudOverrideReason } from "./OrderDetail";

describe("order fraud helpers", () => {
  it("only treats undecided review holds on pending orders as open", () => {
    expect(isOpenFraudReview({ verdict: "review", decision: null }, "pending")).toBe(true);
    expect(isOpenFraudReview({ verdict: "review", decision: "approved" }, "pending")).toBe(false);
    expect(isOpenFraudReview({ verdict: "reject", decision: null }, "fraud")).toBe(false);
    expect(isOpenFraudReview({ verdict: "review", decision: null }, "fraud")).toBe(false);
    expect(isOpenFraudReview(null, "pending")).toBe(false);
  });

  it("requires a non-empty override reason within 2000 characters", () => {
    expect(parseFraudOverrideReason("  ")).toEqual({ ok: false, error: "error.fraud_override_reason" });
    expect(parseFraudOverrideReason("known good")).toEqual({ ok: true, note: "known good" });
    expect(parseFraudOverrideReason(`  ${"x".repeat(2000)}  `)).toEqual({ ok: true, note: "x".repeat(2000) });
    expect(parseFraudOverrideReason("x".repeat(2001))).toEqual({ ok: false, error: "error.validation" });
  });
});
describe("order detail fraud helpers", () => {
  it("detects an open fraud review on a pending order", () => {
