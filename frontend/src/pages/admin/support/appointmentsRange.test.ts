import { describe, expect, it } from "vitest";
import { appointmentRange } from "./appointmentsRange";

describe("appointmentRange", () => {
  const now = new Date(2030, 5, 15, 12, 0, 0); // local Jun 15 2030

  it("upcoming starts today with no end", () => {
    expect(appointmentRange("upcoming", now)).toEqual({ from: "2030-06-15" });
  });

  it("today is a single day", () => {
    expect(appointmentRange("today", now)).toEqual({ from: "2030-06-15", to: "2030-06-15" });
  });

  it("week spans seven days inclusive", () => {
    expect(appointmentRange("week", now)).toEqual({ from: "2030-06-15", to: "2030-06-21" });
  });

  it("all has no bounds", () => {
    expect(appointmentRange("all", now)).toEqual({});
  });
});
