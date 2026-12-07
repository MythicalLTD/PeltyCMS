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
import type { TranslationKey } from "@/lib/i18n-core";
import { applyPlanLabel, type PlanQuote } from "./ServiceManage";
describe("applyPlanLabel", () => {
  const t = ((k: TranslationKey) => k) as (k: TranslationKey) => string;
  it("labels upgrades and downgrades", () => {
    expect(applyPlanLabel("upgrade", t)).toBe("lifecycle.upgrade_now");
    expect(applyPlanLabel("downgrade", t)).toBe("lifecycle.schedule_downgrade");
    expect(applyPlanLabel(undefined, t)).toBe("lifecycle.upgrade_now");
describe("plan quote shape", () => {
  it("keeps upgrade lines and zero-due downgrades distinct", () => {
    const upgrade: PlanQuote = {
      kind: "upgrade",
      from_product_id: "a",
      from_product_name: "Basic",
      to_product_id: "b",
      to_product_name: "Pro",
      old_amount: "10.00",
      new_amount: "20.00",
      due_now: "5.00",
      effective_date: null,
      proration: { days_remaining: 15, days_total: 30, credit: "5.00", charge: "10.00" },
      lines: [
        { description: "Basic → Pro", amount: "10.00" },
        { description: "Basic, unused", amount: "-5.00" },
      ],
    };
    expect(upgrade.lines.reduce((s, l) => s + Number(l.amount), 0)).toBe(5);
    expect(upgrade.due_now).toBe("5.00");
    const downgrade: PlanQuote = {
      ...upgrade,
      kind: "downgrade",
      due_now: "0",
      effective_date: "2026-05-01",
      proration: null,
      lines: [],
    };
    expect(downgrade.lines).toHaveLength(0);
    expect(downgrade.due_now).toBe("0");
import {
  applyPlanLabel,
  quoteLinesTotal,
  quoteMatchesDue,
  type PlanQuote,
} from "./ServiceManage";
      currency: "EUR",
    expect(quoteLinesTotal(upgrade.lines)).toBe(5);
    expect(quoteMatchesDue(upgrade)).toBe(true);
    expect(quoteMatchesDue(downgrade)).toBe(true);
  it("flags preview mismatch when lines drift from due_now", () => {
    expect(
      quoteMatchesDue({
        due_now: "5.00",
        lines: [
          { description: "charge", amount: "10.00" },
          { description: "credit", amount: "-4.99" },
        ],
      }),
    ).toBe(false);
