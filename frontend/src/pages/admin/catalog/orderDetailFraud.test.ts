import { describe, expect, it } from "vitest";
import { isOpenFraudReview } from "./OrderDetail";

describe("order fraud helpers", () => {
  it("only treats undecided review holds on pending orders as open", () => {
    expect(isOpenFraudReview({ verdict: "review", decision: null }, "pending")).toBe(true);
    expect(isOpenFraudReview({ verdict: "review", decision: "approved" }, "pending")).toBe(false);
    expect(isOpenFraudReview({ verdict: "reject", decision: null }, "fraud")).toBe(false);
    expect(isOpenFraudReview({ verdict: "review", decision: null }, "fraud")).toBe(false);
    expect(isOpenFraudReview(null, "pending")).toBe(false);
  });
});
describe("order detail fraud helpers", () => {
  it("detects an open fraud review on a pending order", () => {
