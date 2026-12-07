import { describe, expect, it } from "vitest";
import { isTodoKind, todoKey, withoutDismissed, type ClientTodo } from "./todos";

const sample: ClientTodo[] = [
  { kind: "unverified_email", id: "u1", title: "", href: "/verify-email" },
  { kind: "unpaid_invoice", id: "i1", title: "INV-1", href: "/invoices/i1" },
  { kind: "pending_domain", id: "d1", title: "ex.test", href: "/domains/d1" },
];

describe("client todos", () => {
  it("recognizes known kinds", () => {
    expect(isTodoKind("unpaid_invoice")).toBe(true);
    expect(isTodoKind("bogus")).toBe(false);
  });

  it("builds stable keys and filters dismissals", () => {
    expect(todoKey(sample[0]!)).toBe("unverified_email:u1");
    expect(todoKey({ kind: "ticket_reply", id: null, title: "x", href: "/tickets/t" })).toBe("ticket_reply:/tickets/t");
    expect(withoutDismissed(sample, ["unpaid_invoice:i1"]).map((t) => t.kind)).toEqual([
      "unverified_email",
      "pending_domain",
    ]);
    expect(withoutDismissed(sample, [])).toHaveLength(3);
  });

  it("empty list stays empty (empty-state input)", () => {
    expect(withoutDismissed([], ["unpaid_invoice:i1"])).toEqual([]);
  });
});
