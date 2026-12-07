import { describe, expect, it } from "vitest";
import { stickyColorOk, STICKY_COLORS, WIDGETS } from "./adminOps";

describe("sticky notes helpers", () => {
  it("accepts known colours and rejects others", () => {
    for (const c of STICKY_COLORS) expect(stickyColorOk(c)).toBe(true);
    expect(stickyColorOk("orange")).toBe(false);
    expect(stickyColorOk("")).toBe(false);
  });

  it("registers the notes widget among dashboard widgets", () => {
    expect(WIDGETS).toContain("notes");
  });
});
