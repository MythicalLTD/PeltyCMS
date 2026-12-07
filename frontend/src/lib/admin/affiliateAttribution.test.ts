import { describe, expect, it } from "vitest";
import {
  cookieMaxAgeSecs,
  DEFAULT_AFFILIATE_ATTRIBUTION,
  normalizeAttribution,
} from "./affiliateAttribution";

describe("affiliate attribution settings", () => {
  it("defaults to WHMCS 90-day last-click", () => {
    expect(DEFAULT_AFFILIATE_ATTRIBUTION).toEqual({ cookie_days: 90, mode: "last_click" });
    expect(cookieMaxAgeSecs(90)).toBe(90 * 86_400);
    expect(cookieMaxAgeSecs(1)).toBe(86_400);
  });

  it("normalizes unknown modes to last_click", () => {
    expect(normalizeAttribution({ cookie_days: 14, mode: "first_click" })).toEqual({
      cookie_days: 14,
      mode: "first_click",
    });
    expect(normalizeAttribution({ cookie_days: "30" as unknown as number, mode: "nope" as "last_click" })).toEqual({
      cookie_days: 30,
      mode: "last_click",
    });
    expect(normalizeAttribution(null).mode).toBe("last_click");
  });
});
