import { describe, expect, it } from "vitest";
import { isOpenFraudReview } from "./OrderDetail";

describe("order detail fraud helpers", () => {
  it("detects an open fraud review on a pending order", () => {
    expect(isOpenFraudReview({ verdict: "review", decision: null }, "pending")).toBe(true);
    expect(isOpenFraudReview({ verdict: "review", decision: "approved" }, "pending")).toBe(false);
    expect(isOpenFraudReview({ verdict: "review", decision: null }, "fraud")).toBe(false);
    expect(isOpenFraudReview(null, "pending")).toBe(false);
  });
});