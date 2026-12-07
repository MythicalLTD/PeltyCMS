import { describe, expect, it } from "vitest";

/** Mirrors API validation for invoice generation settings. */
function valid(s: {
  days_before: number;
  domain_days_before: number;
  generate_services: boolean;
  generate_domains: boolean;
  continuous: boolean;
}) {
  return (
    Number.isInteger(s.days_before) &&
    Number.isInteger(s.domain_days_before) &&
    s.days_before >= 0 &&
    s.days_before <= 365 &&
    s.domain_days_before >= 0 &&
    s.domain_days_before <= 365
  );
}

describe("invoice generation settings", () => {
  it("accepts WHMCS-style defaults", () => {
    expect(
      valid({
        days_before: 7,
        domain_days_before: 14,
        generate_services: true,
        generate_domains: true,
        continuous: true,
      }),
    ).toBe(true);
  });

  it("rejects out-of-range days", () => {
    expect(
      valid({
        days_before: 400,
        domain_days_before: 14,
        generate_services: true,
        generate_domains: true,
        continuous: false,
      }),
    ).toBe(false);
  });
});
