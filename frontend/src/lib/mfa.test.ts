import { describe, expect, it } from "vitest";
import { mfaConfirmReady, mfaSecondFactorReady } from "./mfa";

describe("mfa code readiness", () => {
  it("accepts six-digit TOTP", () => {
    expect(mfaSecondFactorReady("123456", false)).toBe(true);
    expect(mfaConfirmReady("123 456")).toBe(true);
    expect(mfaConfirmReady("123456")).toBe(true);
  });

  it("accepts backup codes with optional dash and case", () => {
    expect(mfaSecondFactorReady("abcde-fghij", true)).toBe(true);
    expect(mfaSecondFactorReady("ABCDEFGHIJ", true)).toBe(true);
    expect(mfaSecondFactorReady("short", true)).toBe(false);
    expect(mfaConfirmReady("klmno-pqrst")).toBe(true);
  });
});