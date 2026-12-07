import { describe, expect, it } from "vitest";
import {
  blankPrioritySla, blankSlaPolicy, hoursInput, MAX_SLA_HOURS, minutesInput, minutesUntil,
  prioritySlaValid, slaPolicyValid, slaRowClass, slaSpecificity, slaStateVariant,
} from "@/lib/support/support";

const slaRank = (d: string | null, p: string | null) => slaSpecificity({ department_id: d, priority: p });

describe("SLA policy helpers", () => {
  it("validates like the server", () => {
    expect(slaPolicyValid(blankSlaPolicy)).toBe(true);
    expect(slaPolicyValid({ ...blankSlaPolicy, first_response_minutes: null })).toBe(false);
    expect(slaPolicyValid({ ...blankSlaPolicy, first_response_minutes: null, resolution_minutes: 60 })).toBe(true);
    expect(slaPolicyValid({ ...blankSlaPolicy, first_response_minutes: 0 })).toBe(false);
    expect(slaPolicyValid({ ...blankSlaPolicy, first_response_minutes: 1.5 })).toBe(false);
    expect(slaPolicyValid({ ...blankSlaPolicy, first_response_minutes: 525_601 })).toBe(false);
    expect(slaPolicyValid({ ...blankSlaPolicy, first_response_minutes: 60, resolution_minutes: 30 })).toBe(false);
    expect(slaPolicyValid({ ...blankSlaPolicy, warn_percent: 100 })).toBe(false);
    expect(slaPolicyValid({ ...blankSlaPolicy, first_response_minutes: minutesInput("abc") })).toBe(false);
  });
  it("parses minute inputs", () => {
    expect(minutesInput("")).toBeNull();
    expect(minutesInput(" 45 ")).toBe(45);
  });
  it("ranks specificity like the server", () => {
    expect([slaRank("d", "high"), slaRank("d", null), slaRank(null, "high"), slaRank(null, null)]).toEqual([3, 2, 1, 0]);
  });
  it("maps states to badge variants", () => {
    expect(slaStateVariant("breached")).toBe("destructive");
    expect(slaStateVariant("missed")).toBe("destructive");
    expect(slaStateVariant("warning")).toBe("default");
    expect(slaStateVariant("met")).toBe("secondary");
    expect(slaStateVariant("ok")).toBe("outline");
  });
  it("counts minutes until due", () => {
    const now = Date.parse("2026-01-01T10:00:00Z");
    expect(minutesUntil("2026-01-01T10:30:00Z", now)).toBe(30);
    expect(minutesUntil("2026-01-01T09:00:00Z", now)).toBe(-60);
  });
});

describe("priority SLA hours", () => {
  it("validates like the server", () => {
    const base = blankPrioritySla();
    expect(prioritySlaValid(base)).toBe(true);
    expect(prioritySlaValid({ ...base, targets: [{ priority: "high", response_hours: 4, resolve_hours: 24 }] })).toBe(true);
    expect(prioritySlaValid({ ...base, targets: [{ priority: "high", response_hours: 0, resolve_hours: null }] })).toBe(false);
    expect(prioritySlaValid({ ...base, targets: [{ priority: "high", response_hours: 10, resolve_hours: 5 }] })).toBe(false);
    expect(prioritySlaValid({ ...base, targets: [{ priority: "high", response_hours: MAX_SLA_HOURS + 1, resolve_hours: null }] })).toBe(false);
    expect(prioritySlaValid({ ...base, targets: [{ priority: "nope", response_hours: 1, resolve_hours: null }] })).toBe(false);
    expect(prioritySlaValid({ ...base, targets: [{ priority: "high", response_hours: hoursInput("abc"), resolve_hours: null }] })).toBe(false);
  });
  it("parses hour inputs", () => {
    expect(hoursInput("")).toBeNull();
    expect(hoursInput(" 8 ")).toBe(8);
  });
  it("maps list highlight classes", () => {
    expect(slaRowClass({ sla_state: "breached" })).toBe("bg-destructive/10");
    expect(slaRowClass({ sla_state: "warning" })).toBe("bg-amber-500/10");
    expect(slaRowClass({})).toBeUndefined();
  });
});
