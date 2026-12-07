import { describe, expect, it } from "vitest";
import { defaultPort, formatMinutes, unbilledTicketMinutes, validEmail, type TimeEntry } from "./supportExt";

const entry = (partial: Partial<TimeEntry>): TimeEntry => ({
  id: "x", staff_name: null, minutes: 0, note: "", billable: true, hourly_rate: "0", invoice_id: null, created_at: "", ...partial,
});

describe("supportExt", () => {
  it("ports", () => {
    expect(defaultPort("imap", true)).toBe(993);
    expect(defaultPort("pop3", false)).toBe(110);
  });
  it("minutes", () => {
    expect(formatMinutes(30)).toBe("30m");
    expect(formatMinutes(120)).toBe("2h");
    expect(formatMinutes(95)).toBe("1h 35m");
  });
  it("unbilled minutes", () => {
    expect(unbilledTicketMinutes([
      entry({ id: "a", minutes: 30, billable: true, invoice_id: null }),
      entry({ id: "b", minutes: 20, billable: false }),
      entry({ id: "c", minutes: 10, billable: true, invoice_id: "inv" }),
    ])).toBe(30);
  });
  it("email", () => {
    expect(validEmail("a@b.co")).toBe(true);
    expect(validEmail("a@b")).toBe(false);
    expect(validEmail("a b@c.d")).toBe(false);
  });
});
