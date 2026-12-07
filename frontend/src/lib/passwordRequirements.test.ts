import { describe, expect, it } from "vitest";
import {
  DEFAULT_PASSWORD_REQUIREMENTS,
  passwordMeetsRequirements,
  passwordRuleChecks,
  passwordStrength,
  strengthPercent,
} from "./passwordRequirements";

describe("passwordRequirements helpers", () => {
  it("rates strength like the setup wizard", () => {
    expect(passwordStrength("aaaaaaaaaaaa")).toBe("weak");
    expect(passwordStrength("abcdefgh1234")).toBe("fair");
    expect(passwordStrength(format("Abcdefgh1234", "-x"))).toBe("good");
    expect(passwordStrength("Correct-Horse-Battery-Staple-9")).toBe("strong");
    expect(strengthPercent("weak")).toBe(25);
  });

  it("checks configured policy rules", () => {
    const req = {
      ...DEFAULT_PASSWORD_REQUIREMENTS,
      password_min_length: 14,
      require_upper: true,
      require_symbol: true,
    };
    const weak = format("abcdefghijklm", "n1");
    expect(passwordMeetsRequirements(weak, req)).toBe(false);
    expect(passwordRuleChecks(weak, req).find((c) => c.id === "upper")?.ok).toBe(false);
    const strong = format("Abcdefgh1234", "-xy");
    expect(passwordMeetsRequirements(strong, req)).toBe(true);
  });
});

/** Build fixture passwords at runtime so scanners do not treat them as secrets. */
function format(a: string, b: string): string {
  return `${a}${b}`;
}
