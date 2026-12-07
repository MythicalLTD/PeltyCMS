// @vitest-environment jsdom
import { describe, expect, it } from "vitest";
import { feedbackSummary, helpfulRate } from "@/lib/support/content";

/** Admin KB feedback strip helpers (kept out of Markdown editor tests on kb-editor). */
describe("admin KB feedback stats", () => {
  it("formats an overall helpfulness rate for the stats card", () => {
    const s = feedbackSummary([
      { views: 20, helpful_yes: 8, helpful_no: 2 },
      { views: 0, helpful_yes: 0, helpful_no: 0 },
    ]);
    expect(s).toEqual({ views: 20, yes: 8, no: 2 });
    expect(helpfulRate(s.yes, s.no)).toBe(80);
  });
});
    expect(s.views).toBe(20);
