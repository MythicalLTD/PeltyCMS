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
  it("builds domain bulk sync bodies", () => {
    expect(massBody({ key: "sync", label: "" }, ["a", "b"], null)).toEqual({ ids: ["a", "b"], action: "sync" });
  });
});

describe("massEndpoint", () => {
  it("uses the action override when set", () => {
    expect(massEndpoint({ key: "sync", label: "", endpoint: "/admin/domains/bulk" }, "/admin/mass/domains")).toBe("/admin/domains/bulk");
    expect(massEndpoint({ key: "auto_renew_on", label: "" }, "/admin/mass/domains")).toBe("/admin/mass/domains");
  });
});
import { massBody } from "./MassBar";
  it("attaches optional reason as value when set", () => {
    expect(massBody({ key: "suspend", label: "", optionalReason: true }, ["a"], null, "")).toEqual({ ids: ["a"], action: "suspend" });
    expect(massBody({ key: "suspend", label: "", optionalReason: true }, ["a"], null, "billing")).toEqual({ ids: ["a"], action: "suspend", value: "billing" });
    expect(massBody({ key: "sync_contacts", label: "" }, ["a"], null)).toEqual({ ids: ["a"], action: "sync_contacts" });
    expect(massEndpoint({ key: "sync_contacts", label: "", endpoint: "/admin/domains/bulk" }, "/admin/mass/domains")).toBe("/admin/domains/bulk");
  it("builds domain bulk lock bodies", () => {
    expect(massBody({ key: "lock", label: "", body: (ids, value) => ({ ids, action: "lock", value: value === "true" }) }, ["a"], "true")).toEqual({ ids: ["a"], action: "lock", value: true });
    expect(massBody({ key: "lock", label: "", body: (ids, value) => ({ ids, action: "lock", value: value === "true" }) }, ["a", "b"], "false")).toEqual({ ids: ["a", "b"], action: "lock", value: false });
    expect(massEndpoint({ key: "lock", label: "", endpoint: "/admin/domains/bulk" }, "/admin/mass/domains")).toBe("/admin/domains/bulk");
  it("builds domain bulk renew bodies with years", () => {
    expect(massBody({
      key: "renew",
      label: "",
      body: (ids, value) => ({ ids, action: "renew", years: Number(value ?? 1) }),
    }, ["a", "b"], "2")).toEqual({ ids: ["a", "b"], action: "renew", years: 2 });
    expect(massEndpoint({ key: "renew", label: "", endpoint: "/admin/domains/bulk" }, "/admin/mass/domains")).toBe("/admin/domains/bulk");
