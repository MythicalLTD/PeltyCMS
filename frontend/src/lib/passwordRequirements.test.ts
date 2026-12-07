import { describe, expect, it } from "vitest";
import { passwordRequirementsHint, type PasswordRequirements } from "./passwordRequirements";

const t = (key: string, vars?: Record<string, string | number>) =>
  vars ? `${key}:${JSON.stringify(vars)}` : key;

describe("passwordRequirementsHint", () => {
  it("falls back when requirements are missing", () => {
    expect(passwordRequirementsHint(undefined, "static", t)).toBe("static");
  });

  it("lists enabled complexity rules", () => {
    const r: PasswordRequirements = {
      min_length: 14,
      require_upper: true,
      require_lower: false,
      require_digit: true,
      require_symbol: true,
    };
    const hint = passwordRequirementsHint(r, "static", t);
    expect(hint).toContain("field.password_min_len");
    expect(hint).toContain('"n":14');
    expect(hint).toContain("field.password_need_upper");
    expect(hint).not.toContain("field.password_need_lower");
    expect(hint).toContain("field.password_need_digit");
    expect(hint).toContain("field.password_need_symbol");
  });
});
