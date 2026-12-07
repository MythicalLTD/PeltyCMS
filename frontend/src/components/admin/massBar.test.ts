import { describe, expect, it } from "vitest";
import { massBody, massEndpoint } from "./MassBar";

describe("massBody", () => {
  it("sends value only for actions with options", () => {
    expect(massBody({ key: "suspend", label: "" }, ["a"], null)).toEqual({ ids: ["a"], action: "suspend" });
    expect(massBody({ key: "set_status", label: "", options: [] }, ["a", "b"], "closed")).toEqual({ ids: ["a", "b"], action: "set_status", value: "closed" });
  });
  it("maps the none sentinel to null and honours custom bodies", () => {
    expect(massBody({ key: "set_group", label: "", options: [] }, ["a"], "__none")).toEqual({ ids: ["a"], action: "set_group", value: null });
    expect(massBody({ key: "x", label: "", body: (ids) => ({ ids, action: "assign", value: null }) }, ["a"], null)).toEqual({ ids: ["a"], action: "assign", value: null });
  });
  it("builds domain bulk lock bodies", () => {
    expect(massBody({ key: "lock", label: "", body: (ids, value) => ({ ids, action: "lock", value: value === "true" }) }, ["a"], "true")).toEqual({ ids: ["a"], action: "lock", value: true });
    expect(massBody({ key: "lock", label: "", body: (ids, value) => ({ ids, action: "lock", value: value === "true" }) }, ["a", "b"], "false")).toEqual({ ids: ["a", "b"], action: "lock", value: false });
  });
});

describe("massEndpoint", () => {
  it("uses the action override when set", () => {
    expect(massEndpoint({ key: "lock", label: "", endpoint: "/admin/domains/bulk" }, "/admin/mass/domains")).toBe("/admin/domains/bulk");
    expect(massEndpoint({ key: "auto_renew_on", label: "" }, "/admin/mass/domains")).toBe("/admin/mass/domains");
  });
});
