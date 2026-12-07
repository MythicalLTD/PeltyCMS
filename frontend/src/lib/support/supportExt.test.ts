import { describe, expect, it } from "vitest";
import { defaultPort, formatMinutes, inboundPipeCommand, inboundWebhookPath, validEmail } from "./supportExt";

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
  it("email", () => {
    expect(validEmail("a@b.co")).toBe(true);
    expect(validEmail("a@b")).toBe(false);
    expect(validEmail("a b@c.d")).toBe(false);
  });
  it("inbound routing helpers", () => {
    const id = "11111111-2222-3333-4444-555555555555";
    expect(inboundWebhookPath(id)).toBe(`/api/v1/public/support/inbound/${id}`);
    expect(inboundPipeCommand(id)).toBe(`pelty-server mail pipe --department ${id}`);
  });
});
import { defaultPort, formatMinutes, unbilledTicketMinutes, validEmail, type TimeEntry } from "./supportExt";
const entry = (partial: Partial<TimeEntry>): TimeEntry => ({
  id: "x", staff_name: null, minutes: 0, note: "", billable: true, hourly_rate: "0", invoice_id: null, created_at: "", ...partial,
  it("unbilled minutes", () => {
    expect(unbilledTicketMinutes([
      entry({ id: "a", minutes: 30, billable: true, invoice_id: null }),
      entry({ id: "b", minutes: 20, billable: false }),
      entry({ id: "c", minutes: 10, billable: true, invoice_id: "inv" }),
    ])).toBe(30);
import { defaultPort, formatMinutes, unbilledTicketAmount, unbilledTicketMinutes, validEmail, type TimeEntry } from "./supportExt";
  it("unbilled ticket time", () => {
    const base = { staff_name: "a", note: "", created_at: "", invoice_id: null as string | null };
    const rows = [
      { ...base, id: "1", minutes: 90, billable: true, hourly_rate: "50.00" },
      { ...base, id: "2", minutes: 7, billable: true, hourly_rate: "0.00" },
      { ...base, id: "3", minutes: 15, billable: false, hourly_rate: "0.00" },
    ];
    expect(unbilledTicketMinutes(rows)).toBe(97);
    expect(unbilledTicketAmount(rows, "50.00")).toBeCloseTo(80.83, 2);
    expect(unbilledTicketAmount(rows, "0.00")).toBeCloseTo(75, 2);
