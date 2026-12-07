import { describe, expect, it } from "vitest";
import { enabledSendable, formatBytes, linkOk, monthGrid, move, shiftMonth, toggle } from "./adminOps";

describe("admin ops helpers", () => {
  it("moves and toggles", () => {
    expect(move([1, 2, 3], 0, 1)).toEqual([2, 1, 3]);
    expect(move([1, 2, 3], 0, -1)).toEqual([1, 2, 3]);
    expect(toggle(["stats"], "revenue")).toEqual(["stats", "revenue"]);
    expect(toggle(["stats", "revenue"], "stats")).toEqual(["revenue"]);
  });
  it("validates links like the server", () => {
    expect(linkOk("/admin/billing")).toBe(true);
    expect(linkOk("https://x.test")).toBe(true);
    expect(linkOk("//evil.test")).toBe(false);
    expect(linkOk("javascript:alert(1)")).toBe(false);
  });
  it("builds a Monday-first month grid", () => {
    const g = monthGrid("2026-10"); // 1 Oct 2026 is a Thursday
    expect(g.slice(0, 3)).toEqual([null, null, null]);
    expect(g[3]).toBe("2026-10-01");
    expect(g.filter(Boolean).length).toBe(31);
    expect(shiftMonth("2026-01", -1)).toBe("2025-12");
    expect(shiftMonth("2026-12", 1)).toBe("2027-01");
  });
  it("formats bytes", () => {
    expect(formatBytes(512)).toBe("512 B");
    expect(formatBytes(1536)).toBe("1.5 KB");
    expect(formatBytes(null)).toBe("-");
  });
  it("keeps only enabled sendable templates, sorted", () => {
    const rows = [
      { name: "zebra", vars: [], category: "general", enabled: true },
      { name: "alpha", vars: [], category: "invoice", enabled: true },
      { name: "off", vars: [], category: "general", enabled: false },
    ];
    expect(enabledSendable(rows).map((x) => x.name)).toEqual(["alpha", "zebra"]);
  });
});
import { DEFAULT_WIDGETS, formatBytes, linkOk, monthGrid, move, shiftMonth, toggle, widgetGridClass, WIDGET_GROUPS, WIDGETS } from "./adminOps";
  it("covers default widgets and layout groups", () => {
    const listed = new Set(WIDGET_GROUPS.flatMap((g) => g.widgets));
    for (const w of WIDGETS) expect(listed.has(w)).toBe(true);
    expect(DEFAULT_WIDGETS.length).toBeGreaterThan(5);
    expect(widgetGridClass("stats")).toBe("col-span-full");
    expect(widgetGridClass("orders_today")).toBe("");
