import { describe, expect, it } from "vitest";
import { auditPath, auditQuery, EMPTY_FILTERS } from "./Audit";

describe("audit filters", () => {
  it("drops blank fields", () => {
    expect(auditQuery(EMPTY_FILTERS)).toBe("");
    expect(auditQuery({ ...EMPTY_FILTERS, q: "  ", ip: " ", admin_id: " ", client: " " })).toBe("");
  });
  it("encodes every filter including admin and client", () => {
    const q = new URLSearchParams(auditQuery({
      action: "invoice.",
      admin_id: "11111111-1111-1111-1111-111111111111",
      client: "acme@example.com",
      actor: "a@b",
      ip: "10.0.",
      q: "x y",
      target: "t1",
      from: "2026-01-01",
      to: "2026-01-31",
      system: true,
    }));
    expect(Object.fromEntries(q)).toEqual({
      action: "invoice.",
      admin_id: "11111111-1111-1111-1111-111111111111",
      client: "acme@example.com",
      actor: "a@b",
      ip: "10.0.",
      q: "x y",
      target: "t1",
      from: "2026-01-01",
      to: "2026-01-31",
      system: "true",
    });
  });
  it("omits system=false", () => {
    expect(auditQuery({ ...EMPTY_FILTERS, action: "auth." })).toBe("action=auth.");
  });
  it("keeps the legacy path builder", () => {
    expect(auditPath("auth.", "", { ip: "1.2.3.4" })).toBe("/admin/audit-logs?action=auth.&ip=1.2.3.4");
    expect(auditPath("", "", { admin_id: "a1", client: "c1" })).toBe("/admin/audit-logs?admin_id=a1&client=c1");
  });
});
import { auditFiltersFromSearch, auditPath, auditQuery, EMPTY_FILTERS } from "./Audit";
  it("reads filters from the page URL", () => {
    const params = new URLSearchParams("action=auth.&admin_id=a&client_id=c&system=true");
    expect(auditFiltersFromSearch(params)).toEqual({
      ...EMPTY_FILTERS,
      action: "auth.",
      admin_id: "a",
      client_id: "c",
