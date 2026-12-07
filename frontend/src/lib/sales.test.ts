import { describe, expect, it } from "vitest";
import {
  blankSaleForm,
  duplicateSaleForm,
  fromLocalInput,
  saleFormValid,
  salePrice,
  saleFor,
  saleStatus,
  timeLeft,
  toLocalInput,
  type PublicSale,
  type Sale,
  type SaleForm,
} from "./sales";

const s = (id: string, percent: string, products: string[], groups: string[]): PublicSale => ({
  id, name: id, percent, product_ids: products, group_ids: groups, ends_at: "2099-01-01T00:00:00Z",
});

const sale = (partial: Partial<Sale>): Sale => ({
  id: "1",
  name: "Weekend",
  percent: "20",
  product_ids: ["p"],
  group_ids: [],
  starts_at: "2026-01-01T00:00:00Z",
  ends_at: "2026-01-08T00:00:00Z",
  enabled: true,
  ...partial,
});

describe("sales", () => {
  it("picks the highest matching sale", () => {
    const list = [s("a", "10", ["p"], []), s("b", "25", [], ["g"]), s("c", "50", ["x"], [])];
    expect(saleFor(list, "p", "g")?.id).toBe("b");
    expect(saleFor(list, "p", "other")?.id).toBe("a");
    expect(saleFor(list, "q", "h")).toBeNull();
  });

  it("prices and counts down", () => {
    expect(salePrice("10.00", "25")).toBe("7.50");
    expect(salePrice("4.99", "10")).toBe("4.49");
    expect(timeLeft("2026-01-02T01:30:00Z", Date.parse("2026-01-01T00:00:00Z"))).toEqual({ d: 1, h: 1, m: 30 });
    expect(timeLeft("2026-01-01T00:00:00Z", Date.parse("2026-01-01T00:00:01Z"))).toBeNull();
  });

  it("round-trips local datetimes", () => {
    const iso = "2026-03-04T05:06:00.000Z";
    expect(fromLocalInput(toLocalInput(iso))).toBe(iso);
  });

  it("classifies sale lifecycle", () => {
    const now = Date.parse("2026-01-04T12:00:00Z");
    expect(saleStatus(sale({ enabled: false }), now)).toBe("off");
    expect(saleStatus(sale({ starts_at: "2026-01-05T00:00:00Z" }), now)).toBe("scheduled");
    expect(saleStatus(sale({}), now)).toBe("running");
    expect(saleStatus(sale({ ends_at: "2026-01-03T00:00:00Z" }), now)).toBe("ended");
  });

  it("validates the admin form like the server", () => {
    const ok: SaleForm = {
      name: "Launch",
      percent: "15.5",
      product_ids: ["p"],
      group_ids: [],
      starts: "2026-01-01T00:00",
      ends: "2026-01-02T00:00",
      enabled: true,
    };
    expect(saleFormValid(ok)).toBe(true);
    expect(saleFormValid({ ...ok, name: "" })).toBe(false);
    expect(saleFormValid({ ...ok, percent: "96" })).toBe(false);
    expect(saleFormValid({ ...ok, percent: "1.234" })).toBe(false);
    expect(saleFormValid({ ...ok, product_ids: [], group_ids: [] })).toBe(false);
    expect(saleFormValid({ ...ok, ends: "2025-12-31T00:00" })).toBe(false);
  });

  it("builds blank and duplicate forms", () => {
    const now = new Date("2026-06-01T10:00:00Z");
    const blank = blankSaleForm(now);
    expect(blank.percent).toBe("20");
    expect(blank.enabled).toBe(true);
    expect(blank.product_ids).toEqual([]);
    expect(saleFormValid({ ...blank, name: "x", product_ids: ["p"] })).toBe(true);

    const dup = duplicateSaleForm(sale({ name: "Black Friday", percent: "30.00", group_ids: ["g"] }), now);
    expect(dup.name).toBe("Black Friday");
    expect(dup.percent).toBe("30");
    expect(dup.group_ids).toEqual(["g"]);
    expect(dup.enabled).toBe(true);
    expect(dup.starts).toBe(toLocalInput(now.toISOString()));
  });
});
