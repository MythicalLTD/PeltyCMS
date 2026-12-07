import { describe, expect, it } from "vitest";
import { isInvoiceOverdue } from "./billing";

describe("isInvoiceOverdue", () => {
  const now = new Date("2026-06-15T12:00:00Z");

  it("is true only for unpaid invoices past due", () => {
    expect(isInvoiceOverdue({ status: "unpaid", due_at: "2026-06-14T00:00:00Z" }, now)).toBe(true);
    expect(isInvoiceOverdue({ status: "unpaid", due_at: "2026-06-15T00:00:00Z" }, now)).toBe(false);
    expect(isInvoiceOverdue({ status: "paid", due_at: "2026-06-01T00:00:00Z" }, now)).toBe(false);
    expect(isInvoiceOverdue({ status: "unpaid", due_at: null }, now)).toBe(false);
  });
});
