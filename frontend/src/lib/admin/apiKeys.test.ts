import { describe, expect, it } from "vitest";
import {
  filterScopes,
  groupScopes,
  parseIpList,
  scopeGroup,
  selectReadScopes,
  toggleAllScopes,
  toggleScope,
} from "./apiKeys";

describe("api key scope helpers", () => {
  it("parses IP / CIDR lists", () => {
    expect(parseIpList(" 203.0.113.7 , 10.0.0.0/8\n2001:db8::/32 ")).toEqual([
      "203.0.113.7",
      "10.0.0.0/8",
      "2001:db8::/32",
    ]);
    expect(parseIpList("")).toEqual([]);
  });

  it("groups and filters scopes", () => {
    expect(scopeGroup("customers.manage")).toBe("customers");
    expect(scopeGroup("admin.access")).toBe("admin");
    const g = groupScopes(["invoices.read", "admin.access", "customers.manage", "customers.read"]);
    expect(g.map(([c]) => c)).toEqual(["admin", "customers", "invoices"]);
    expect(g[1]?.[1]).toEqual(["customers.manage", "customers.read"]);
    expect(filterScopes(["customers.manage", "invoices.read"], "READ")).toEqual(["invoices.read"]);
    expect(filterScopes(["a"], "  ")).toEqual(["a"]);
  });

  it("toggles selections", () => {
    expect(toggleScope(["admin.access"], "customers.read", true)).toEqual([
      "admin.access",
      "customers.read",
    ]);
    expect(toggleScope(["admin.access", "customers.read"], "customers.read", false)).toEqual([
      "admin.access",
    ]);
    const all = ["admin.access", "customers.read", "invoices.read"];
    expect(toggleAllScopes([], all)).toEqual(all);
    expect(toggleAllScopes(all, all)).toEqual([]);
    expect(selectReadScopes(["admin.access", "customers.manage", "customers.read", "invoices.manage"])).toEqual([
      "admin.access",
      "customers.read",
    ]);
  });
});
