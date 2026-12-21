import { describe, expect, it } from "vitest";
import { hitHref, hitText, matchActions, matchPages, resultGroups, splitMatch, suggestedPages } from "@/lib/palette";
import { categoryForPath } from "@/lib/navRegistry";

const t = (k: string) => k;

describe("palette suggestions", () => {
  it("lists primary pages and skips recents", () => {
    const pages = [{ to: "/a", primary: true }, { to: "/b" }, { to: "/c", primary: true }];
    expect(suggestedPages(pages, ["/a"]).map((p) => p.to)).toEqual(["/c"]);
  });
});

describe("categoryForPath", () => {
  it("resolves hubs, aliases and leaves", () => {
    expect(categoryForPath("admin", "/admin/hub/billing")).toMatchObject({ hub: true, cat: { id: "billing" } });
    expect(categoryForPath("admin", "/admin/settings")).toMatchObject({ hub: true, cat: { id: "system" } });
    expect(categoryForPath("admin", "/admin/invoices/x")).toMatchObject({ hub: false, cat: { id: "billing" } });
    expect(categoryForPath("client", "/hub/account")).toMatchObject({ hub: true, cat: { id: "account" } });
    expect(categoryForPath("admin", "/admin")?.cat.id).toBe("dashboard");
  });
  it("admin dashboard is a single direct link", () => {
    expect(categoryForPath("admin", "/admin")?.cat.items).toHaveLength(1);
  });
});

describe("palette matching", () => {
  it("marks the match without losing accents or characters that fold longer", () => {
    expect(splitMatch("Ștefan Pop", "stef")).toEqual(["", "Ștef", "an Pop"]);
    expect(splitMatch("INV-1001", "#1001")).toEqual(["INV-", "1001", ""]);
    expect(splitMatch("e\u0301te\u0301 x", "x")).toEqual(["e\u0301te\u0301 ", "x", ""]);
    expect(splitMatch("abc", "z")).toBeNull();
    expect(splitMatch("abc", "#")).toBeNull();
  });
  it("finds pages by words spread over title and category", () => {
    const pages = [{ title: "Tax", group: "Billing", hint: "VAT rates" }, { title: "Billing tools", group: "Billing", hint: "" }];
    expect(matchPages(pages, "billing tax").map((p) => p.title)).toEqual(["Tax"]);
    expect(matchPages(pages, "bill").map((p) => p.title)).toEqual(["Billing tools", "Tax"]);
  });
  it("finds pages by keywords and with a typo", () => {
    const pages = [{ title: "System health", group: "System", hint: "Checks", keywords: "updates version" }, { title: "Invoices", group: "Billing", hint: "" }];
    expect(matchPages(pages, "updates").map((p) => p.title)).toEqual(["System health"]);
    expect(matchPages(pages, "updtes").map((p) => p.title)).toEqual(["System health"]);
    expect(matchPages(pages, "invocies").map((p) => p.title)).toEqual(["Invoices"]);
    expect(matchPages(pages, "upd").map((p) => p.title)).toEqual(["System health"]);
    expect(matchPages(pages, "zzzz")).toEqual([]);
  });
  it("finds actions by synonym, every word required", () => {
    const actions = [{ label: "Add client", words: "new add" }, { label: "New invoice", words: "new add" }];
    expect(matchActions(actions, "new client").map((a) => a.label)).toEqual(["Add client"]);
    expect(matchActions(actions, "client john")).toEqual([]);
  });
});

describe("palette records", () => {
  it("offers only types the staff member can read", () => {
    expect(resultGroups("admin", ["customers.read", "catalog.manage"])).toEqual(["customers", "products"]);
    expect(resultGroups("admin")).toHaveLength(9);
  });
  it("labels and links a hit", () => {
    expect(hitText("customers", { id: "1", name: "", organization: "Acme", email: "a@x.test" }, t, "en")).toEqual({ title: "Acme", detail: "a@x.test" });
    expect(hitText("invoices", { id: "1", number: "INV-1", total: "5.00", currency: "EUR", customer: "a@x.test" }, t, "en")).toEqual({ title: "INV-1", detail: "€5.00 · a@x.test" });
    expect(hitHref("admin", "quotes", { id: "1" })).toBe("/admin/quotes?view=1");
    expect(hitHref("client", "services", { id: "1" })).toBe("/services/1");
  });
});
