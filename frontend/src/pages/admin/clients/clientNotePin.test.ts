import { describe, expect, it } from "vitest";
import { notePinBody, notePinPath, sortNotesByPin } from "./clientNotePin";

describe("notePinPath", () => {
  it("encodes ids for the dedicated pin endpoint", () => {
    expect(notePinPath("c 1", "n/2")).toBe("/admin/customers/c%201/notes/n%2F2/pin");
  });
});

describe("notePinBody", () => {
  it("sends only the sticky flag", () => {
    expect(notePinBody(true)).toEqual({ sticky: true });
    expect(notePinBody(false)).toEqual({ sticky: false });
  });
});

describe("sortNotesByPin", () => {
  it("keeps pinned notes above newer unpinned ones", () => {
    const notes = [
      { id: "u1", sticky: false, pinned_at: null, created_at: "2025-02-01T00:00:00Z" },
      { id: "p1", sticky: true, pinned_at: "2025-01-01T00:00:00Z", created_at: "2024-01-01T00:00:00Z" },
      { id: "p2", sticky: true, pinned_at: "2025-01-02T00:00:00Z", created_at: "2024-06-01T00:00:00Z" },
      { id: "u0", sticky: false, pinned_at: null, created_at: "2025-03-01T00:00:00Z" },
    ];
    expect(sortNotesByPin(notes).map((n) => n.id)).toEqual(["p2", "p1", "u0", "u1"]);
  });
});
