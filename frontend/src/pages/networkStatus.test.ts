import { describe, expect, it } from "vitest";
import { componentHealth, filterAdminIssues, groupIssues, type NetworkIssue } from "./NetworkStatus";

const base: NetworkIssue = {
  id: "1",
  title: "x",
  description: "",
  component: "",
  kind: "outage",
  priority: "low",
  status: "investigating",
  starts_at: "2026-01-01T00:00:00Z",
  ends_at: null,
  created_at: "",
  updated_at: "",
  updates: [],
};

describe("network status grouping", () => {
  it("splits active, future scheduled and resolved", () => {
    const now = Date.parse("2026-06-01T00:00:00Z");
    const g = groupIssues([
      base,
      { ...base, id: "2", status: "scheduled", kind: "maintenance", starts_at: "2026-07-01T00:00:00Z" },
      { ...base, id: "3", status: "scheduled", starts_at: "2026-05-01T00:00:00Z" },
      { ...base, id: "4", status: "resolved" },
    ], now);
    expect(g.active.map((i) => i.id)).toEqual(["1", "3"]);
    expect(g.scheduled.map((i) => i.id)).toEqual(["2"]);
    expect(g.resolved.map((i) => i.id)).toEqual(["4"]);
  });

  it("summarises worst open kind per named component", () => {
    const now = Date.parse("2026-06-01T00:00:00Z");
    const health = componentHealth([
      { ...base, id: "1", component: "EU-1", kind: "degraded" },
      { ...base, id: "2", component: "EU-1", kind: "outage" },
      { ...base, id: "3", component: "API", kind: "maintenance", status: "scheduled", starts_at: "2026-07-01T00:00:00Z" },
      { ...base, id: "4", component: "EU-1", status: "resolved" },
      { ...base, id: "5", component: "  ", kind: "outage" },
    ], now);
    expect(health).toEqual([
      { name: "API", kind: "maintenance", status: "scheduled" },
      { name: "EU-1", kind: "outage", status: "investigating" },
    ]);
  });

  it("returns no components when everything is resolved or unnamed", () => {
    expect(componentHealth([
      { ...base, id: "1", component: "EU-1", status: "resolved" },
      { ...base, id: "2", component: "   ", kind: "outage" },
    ])).toEqual([]);
  });
});

describe("admin filters", () => {
  it("filters open, scheduled and resolved", () => {
    const now = Date.parse("2026-06-01T00:00:00Z");
    const items: NetworkIssue[] = [
      base,
      { ...base, id: "2", status: "scheduled", starts_at: "2026-07-01T00:00:00Z" },
      { ...base, id: "3", status: "resolved" },
    ];
    expect(filterAdminIssues(items, "all", now).map((i) => i.id)).toEqual(["1", "2", "3"]);
    expect(filterAdminIssues(items, "open", now).map((i) => i.id)).toEqual(["1", "2"]);
    expect(filterAdminIssues(items, "scheduled", now).map((i) => i.id)).toEqual(["2"]);
    expect(filterAdminIssues(items, "resolved", now).map((i) => i.id)).toEqual(["3"]);
  });
});
import { componentHealth, groupIssues, type NetworkIssue } from "./NetworkStatus";
const base: NetworkIssue = { id: "1", title: "x", description: "", component: "", kind: "outage", priority: "low", status: "investigating", starts_at: "2026-01-01T00:00:00Z", ends_at: null, created_at: "", updated_at: "", updates: [] };
  it("summarises worst open kind per named component", () => {
    const health = componentHealth([
      { ...base, id: "1", component: "EU-1", kind: "degraded" },
      { ...base, id: "2", component: "EU-1", kind: "outage" },
      { ...base, id: "3", component: "API", kind: "maintenance", status: "scheduled", starts_at: "2026-07-01T00:00:00Z" },
      { ...base, id: "4", component: "EU-1", status: "resolved" },
      { ...base, id: "5", component: "  ", kind: "outage" },
    expect(health).toEqual([
      { name: "API", kind: "maintenance", status: "scheduled" },
      { name: "EU-1", kind: "outage", status: "investigating" },
    ]);
