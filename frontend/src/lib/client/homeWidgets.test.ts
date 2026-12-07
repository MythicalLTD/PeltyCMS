import { describe, expect, it } from "vitest";
import { HOME_WIDGETS, enabledHomeWidgets, homeWidgetOn } from "./homeWidgets";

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
});
