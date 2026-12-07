import { describe, expect, it } from "vitest";
import { massBody } from "@/components/admin/MassBar";
import { serviceMassActions, serviceMassBody } from "./serviceMass";

describe("serviceMassActions", () => {
  const t = (k: string) => `t:${k}`;
  const tCode = (k: string) => `code:${k}`;

  it("lists suspend, unsuspend, terminate, cancel, and cancel at end of period", () => {
    const keys = serviceMassActions(t, tCode).map((a) => a.key);
    expect(keys).toEqual(["suspend", "unsuspend", "terminate", "cancel", "cancel_end_of_period"]);
  });

  it("marks lifecycle actions as optionally reason-backed", () => {
    for (const a of serviceMassActions(t, tCode)) {
      expect(a.optionalReason).toBe(true);
    }
  });
});

describe("serviceMassBody", () => {
  const suspend = { key: "suspend", label: "", optionalReason: true };

  it("omits value when reason is blank", () => {
    expect(serviceMassBody(suspend, ["id-1"], "")).toEqual({ ids: ["id-1"], action: "suspend" });
    expect(serviceMassBody(suspend, ["id-1"], "   ")).toEqual({ ids: ["id-1"], action: "suspend" });
  });

  it("sends trimmed reason as value", () => {
    expect(serviceMassBody(suspend, ["a", "b"], "  abuse  ")).toEqual({
      ids: ["a", "b"],
      action: "suspend",
      value: "abuse",
    });
  });

  it("matches massBody for optionalReason actions", () => {
    expect(massBody(suspend, ["x"], null, "note")).toEqual(serviceMassBody(suspend, ["x"], "note"));
  });
});