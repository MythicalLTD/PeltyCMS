import { describe, expect, it } from "vitest";
import { cleanSegment, confirmSendMessage, emptySegment, localToIso, MERGE_KEY, normalizeGroupIds, progress, takeMergeIds } from "./Campaigns";

describe("campaign helpers", () => {
  it("cleans segments", () => {
    expect(cleanSegment({ ...emptySegment(), country: " ro ", currency: "", client_group_id: "g1", client_group_ids: ["g2"] })).toMatchObject({
      country: "RO",
      currency: null,
      statuses: ["active"],
      client_group_id: null,
      client_group_ids: ["g2", "g1"],
    });
  });
  it("merges legacy client_group_id", () => {
    expect(normalizeGroupIds({ client_group_id: "a", client_group_ids: [] })).toEqual(["a"]);
    expect(normalizeGroupIds({ client_group_id: "a", client_group_ids: ["a", "b"] })).toEqual(["a", "b"]);
  });
  it("builds send confirm text with dry-run counts", () => {
    expect(confirmSendMessage("Send?", null)).toBe("Send?");
    expect(confirmSendMessage("Send?", { recipients: 12, opted_out: 0 })).toBe("Send? (12)");
    expect(confirmSendMessage("Send?", { recipients: 12, opted_out: 3 })).toBe("Send? (12 · 3)");
  });
  it("computes progress", () => {
    expect(progress({ total: 0, sent: 0, failed: 0, skipped: 0 })).toBe(0);
    expect(progress({ total: 4, sent: 2, failed: 0, skipped: 1 })).toBe(75);
  });
  it("takes the mail-merge selection once", () => {
    const m = new Map<string, string>([[MERGE_KEY, JSON.stringify(["a", 3, "b"])]]);
    const store = { getItem: (k: string) => m.get(k) ?? null, removeItem: (k: string) => void m.delete(k) };
    expect(takeMergeIds(store)).toEqual(["a", "b"]);
    expect(takeMergeIds(store)).toEqual([]);
    m.set(MERGE_KEY, "{bad");
    expect(takeMergeIds(store)).toEqual([]);
  });
  it("converts local datetime to ISO", () => {
    expect(localToIso("")).toBeNull();
    expect(localToIso("nope")).toBeNull();
    expect(localToIso("2030-01-02T03:04")).toMatch(/^2030-01-0[12]T/);
  });
});
