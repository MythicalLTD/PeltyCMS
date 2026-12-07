import { describe, expect, it } from "vitest";
import { normalizeCreatorCode } from "./creatorCodes";

/** Mirrors Order page deep-link validation for referral/creator codes. */
export function creatorCodeFromSearch(params: URLSearchParams): string | null {
  const raw = params.get("creator_code") ?? params.get("ref") ?? "";
  return normalizeCreatorCode(raw);
}

describe("order creator code deep links", () => {
  it("reads creator_code or ref query params", () => {
    expect(creatorCodeFromSearch(new URLSearchParams("creator_code=Cool_1"))).toBe("cool_1");
    expect(creatorCodeFromSearch(new URLSearchParams("ref=abc123def4"))).toBe("abc123def4");
    expect(creatorCodeFromSearch(new URLSearchParams())).toBeNull();
  });
});