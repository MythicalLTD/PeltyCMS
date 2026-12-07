import { describe, expect, it } from "vitest";
import { DEFAULT_TAX_SETTINGS, type TaxSettings } from "./Tax";

describe("tax settings", () => {
  it("defaults require_vies off so reverse charge still works on format alone", () => {
    expect(DEFAULT_TAX_SETTINGS.require_vies).toBe(false);
    expect(DEFAULT_TAX_SETTINGS.reverse_charge).toBe(false);
  });

  it("merges API payloads that omit require_vies", () => {
    const partial = { enabled: true, inclusive: false, home_country: "DE", reverse_charge: true } as TaxSettings;
    const merged: TaxSettings = { ...DEFAULT_TAX_SETTINGS, ...partial };
    expect(merged.require_vies).toBe(false);
    expect(merged.reverse_charge).toBe(true);
    expect(merged.home_country).toBe("DE");
  });
});
