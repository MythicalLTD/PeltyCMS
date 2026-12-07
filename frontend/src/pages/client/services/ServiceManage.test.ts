import { describe, expect, it } from "vitest";
import { cancelReasonLabel } from "./ServiceManage";

describe("cancelReasonLabel", () => {
  it("combines preset label and note", () => {
    expect(cancelReasonLabel({ reason_label: "Too expensive", reason: "budget" })).toBe(
      "Too expensive: budget",
    );
  });

  it("falls back to label or free text", () => {
    expect(cancelReasonLabel({ reason_label: "Other", reason: "" })).toBe("Other");
    expect(cancelReasonLabel({ reason_label: null, reason: "moving" })).toBe("moving");
  });

  it("does not duplicate a snapshotted label", () => {
    expect(cancelReasonLabel({ reason_label: "Too expensive", reason: "Too expensive" })).toBe(
      "Too expensive",
    );
  });
});
