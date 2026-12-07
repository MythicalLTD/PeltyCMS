import { describe, expect, it } from "vitest";
import { HOME_WIDGETS, enabledHomeWidgets, homeWidgetEditorOrder, homeWidgetOn, moveHomeWidget, toggleHomeWidget } from "./homeWidgets";

describe("homeWidgets", () => {
  it("defaults to every panel when config is empty", () => {
    expect(enabledHomeWidgets(undefined)).toEqual([...HOME_WIDGETS]);
    expect(enabledHomeWidgets([])).toEqual([...HOME_WIDGETS]);
    expect(enabledHomeWidgets(["bogus"])).toEqual([...HOME_WIDGETS]);
  });

  it("keeps configured order and drops unknowns", () => {
    expect(enabledHomeWidgets(["kb", "domains", "nope", "invoices"])).toEqual(["kb", "domains", "invoices"]);
    expect(homeWidgetOn(["services", "tickets"], "tickets")).toBe(true);
    expect(homeWidgetOn(["services", "tickets"], "domains")).toBe(false);
  });

  it("orders the admin editor with enabled panels first", () => {
    expect(homeWidgetEditorOrder(["kb", "services"])).toEqual(["kb", "services", "invoices", "tickets", "domains", "announcements"]);
  });

  it("toggles and moves without losing order", () => {
    const on = toggleHomeWidget(["kb", "services"], "tickets", true);
    expect(on).toEqual(["kb", "services", "tickets"]);
    const off = toggleHomeWidget(on, "services", false);
    expect(off).toEqual(["kb", "tickets"]);
    expect(moveHomeWidget(["kb", "services", "tickets"], "tickets", -1)).toEqual(["kb", "tickets", "services"]);
    expect(toggleHomeWidget(["services"], "services", false)).toEqual([...HOME_WIDGETS]);
  });
});