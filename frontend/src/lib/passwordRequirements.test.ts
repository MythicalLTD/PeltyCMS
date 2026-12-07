import { describe, expect, it } from "vitest";
import {
  passwordMeetsRequirements,
  passwordRequirementsHint,
  passwordRequirementsItems,
  type PasswordRequirements,
} from "./passwordRequirements";

const t = (key: string, vars?: Record<string, string | number>) =>
  vars ? `${key}:${JSON.stringify(vars)}` : key;

const base: PasswordRequirements = {
  min_length: 14,
  require_upper: true,
  require_lower: false,
  require_digit: true,
  require_symbol: true,
};

describe("passwordRequirementsHint", () => {
  it("falls back when requirements are missing", () => {
    expect(passwordRequirementsHint(undefined, "static", t)).toBe("static");
  });

  it("lists enabled complexity rules", () => {
    const hint = passwordRequirementsHint(base, "static", t);
    expect(hint).toContain("field.password_min_len");
    expect(hint).toContain('"n":14');
    expect(hint).toContain("field.password_need_upper");
    expect(hint).not.toContain("field.password_need_lower");
    expect(hint).toContain("field.password_need_digit");
    expect(hint).toContain("field.password_need_symbol");
  });
});

describe("passwordRequirementsItems / passwordMeetsRequirements", () => {
  it("tracks unmet rules while typing", () => {
    const items = passwordRequirementsItems(base, "short");
    expect(items.find((i) => i.id === "min_length")?.met).toBe(false);
    expect(items.find((i) => i.id === "upper")?.met).toBe(false);
    expect(passwordMeetsRequirements(base, "short")).toBe(false);
  });

  it("accepts a password that satisfies live policy", () => {
    const pw = "LongEnough-Pass1!";
    expect(passwordMeetsRequirements(base, pw)).toBe(true);
    expect(passwordRequirementsItems(base, pw).every((i) => i.met)).toBe(true);
  });

  it("defaults to min 12 when policy has not loaded", () => {
    expect(passwordMeetsRequirements(undefined, "twelvechars!!")).toBe(true);
    expect(passwordMeetsRequirements(undefined, "short")).toBe(false);
  });
});
