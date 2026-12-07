import { describe, expect, it } from "vitest";
import { mergeMoveLabelKey, mergePreviewLines, mergeTargetLabel } from "./clientMerge";

function mergeT(key: string, vars?: Record<string, string | number>): string {
  return `${key}:${vars?.count ?? 0}`;
}

describe("clientMerge helpers", () => {
  it("labels the surviving client with org or name", () => {
    expect(mergeTargetLabel({ email: "a@x.test", organization: "Acme", first_name: "A", last_name: "B" })).toBe("Acme · a@x.test");
    expect(mergeTargetLabel({ email: "a@x.test", organization: "", first_name: "Ada", last_name: "Lovelace" })).toBe("Ada Lovelace · a@x.test");
    expect(mergeTargetLabel({ email: "a@x.test", organization: "", first_name: "", last_name: "" })).toBe("a@x.test");
  });

  it("maps known move keys and falls back to other", () => {
    expect(mergeMoveLabelKey("notes")).toBe("client_actions.merge_move.notes");
    expect(mergeMoveLabelKey("weird_table")).toBe("client_actions.merge_move.other");
  });

  it("formats non-zero preview lines", () => {
    expect(mergePreviewLines([
      { key: "services", count: 2 },
      { key: "notes", count: 0 },
      { key: "tickets", count: 1 },
    ], mergeT)).toEqual([
      "client_actions.merge_move.services:2",
      "client_actions.merge_move.tickets:1",
    ]);
  });
});
