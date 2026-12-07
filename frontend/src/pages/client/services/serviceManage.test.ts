import { describe, expect, it } from "vitest";
import { configSelection, type ProductOption } from "./ServiceManage";

const opts: ProductOption[] = [
  { id: "loc", name: "Location", required: true, option_type: "dropdown", qty_min: 0, qty_max: 0, choices: [{ id: "a", label: "A", prices: [] }, { id: "b", label: "B", prices: [] }] },
  { id: "ram", name: "RAM", required: true, option_type: "quantity", qty_min: 1, qty_max: 8, choices: [{ id: "unit", label: "GB", prices: [] }] },
];

describe("configSelection", () => {
  it("keeps choice ids as strings and quantity as numbers", () => {
    expect(configSelection(opts, { loc: "b", ram: "4" })).toEqual({ loc: "b", ram: 4 });
  });

  it("skips empty values", () => {
    expect(configSelection(opts, { loc: "", ram: 2 })).toEqual({ ram: 2 });
  });
});
