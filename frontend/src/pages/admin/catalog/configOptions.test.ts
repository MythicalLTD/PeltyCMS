import { describe, expect, it } from "vitest";
import { optionDraftFrom, optionPayload } from "./ConfigOptions";
import type { ConfigOption } from "@/pages/client/services/Order";

describe("config option payload", () => {
  it("keeps one choice for quantity, omits empty prices", () => {
    const p = optionPayload({ name: " RAM ", option_type: "quantity", required: true, qty_min: 1, qty_max: 16, choices: [{ label: "GB", prices: { "EUR|monthly": "1.25", "EUR|annual": " " } }, { label: "Extra", prices: {} }] });
    expect(p).toEqual({ name: "RAM", option_type: "quantity", required: true, qty_min: 1, qty_max: 16, choices: [{ label: "GB", prices: [{ currency: "EUR", cycle: "monthly", amount: "1.25" }] }] });
  });
  it("forces yes/no optional", () => {
    expect(optionPayload({ name: "B", option_type: "yesno", required: true, qty_min: 0, qty_max: 100, choices: [{ label: "Yes", prices: {} }] }).required).toBe(false);
  });
  it("preserves choice ids when editing", () => {
    const p = optionPayload({
      name: "Location", option_type: "dropdown", required: true, qty_min: 0, qty_max: 100,
      choices: [{ id: "c1", label: "EU", prices: { "EUR|monthly": "0" } }, { id: "c2", label: "US", prices: {} }],
    });
    expect(p.choices).toEqual([
      { id: "c1", label: "EU", prices: [{ currency: "EUR", cycle: "monthly", amount: "0" }] },
      { id: "c2", label: "US", prices: [] },
    ]);
  });
});

describe("optionDraftFrom", () => {
  it("maps catalog option into an editable draft", () => {
    const o: ConfigOption = {
      id: "opt", name: "RAM", required: true, option_type: "quantity", qty_min: 1, qty_max: 8,
      choices: [{ id: "gb", label: "GB", prices: [{ currency: "EUR", cycle: "monthly", amount: "1.2500" }] }],
    };
    expect(optionDraftFrom(o)).toEqual({
      name: "RAM", option_type: "quantity", required: true, qty_min: 1, qty_max: 8,
      choices: [{ id: "gb", label: "GB", prices: { "EUR|monthly": "1.2500" } }],
    });
  });
});
