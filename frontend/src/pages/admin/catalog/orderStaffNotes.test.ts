import { describe, expect, it } from "vitest";
import { ORDER_NOTE_MAX, orderNoteMeta, validOrderNote } from "./orderStaffNotes";

describe("validOrderNote", () => {
  it("rejects blank and oversized notes", () => {
    expect(validOrderNote("")).toBe(false);
    expect(validOrderNote("   ")).toBe(false);
    expect(validOrderNote("ok")).toBe(true);
    expect(validOrderNote("x".repeat(ORDER_NOTE_MAX))).toBe(true);
    expect(validOrderNote("x".repeat(ORDER_NOTE_MAX + 1))).toBe(false);
  });
});

describe("orderNoteMeta", () => {
  it("formats author and time", () => {
    expect(orderNoteMeta("Ada", "2024-01-02T03:04:05Z", () => "when")).toBe("Ada · when");
    expect(orderNoteMeta(null, "2024-01-02T03:04:05Z", () => "when")).toBe("- · when");
    expect(orderNoteMeta("  ", "t", () => "when", "System")).toBe("System · when");
  });
});
