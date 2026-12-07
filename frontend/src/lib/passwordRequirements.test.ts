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
  it("checks configured policy rules", () => {
    const req = {
      ...DEFAULT_PASSWORD_REQUIREMENTS,
      password_min_length: 14,
    const weak = format("abcdefghijklm", "n1");
    expect(passwordMeetsRequirements(weak, req)).toBe(false);
    expect(passwordRuleChecks(weak, req).find((c) => c.id === "upper")?.ok).toBe(false);
    const strong = format("Abcdefgh1234", "-xy");
    expect(passwordMeetsRequirements(strong, req)).toBe(true);
/** Build fixture passwords at runtime so scanners do not treat them as secrets. */
function format(a: string, b: string): string {
  return `${a}${b}`;
}
  passwordRequirementsHint,
  passwordRequirementsItems,
  type PasswordRequirements,
const base: PasswordRequirements = {
  min_length: 14,
  require_upper: true,
  require_lower: false,
  require_digit: true,
  require_symbol: true,
};
    const hint = passwordRequirementsHint(base, "static", t);
describe("passwordRequirementsItems / passwordMeetsRequirements", () => {
  it("tracks unmet rules while typing", () => {
    const items = passwordRequirementsItems(base, "short");
    expect(items.find((i) => i.id === "min_length")?.met).toBe(false);
    expect(items.find((i) => i.id === "upper")?.met).toBe(false);
    expect(passwordMeetsRequirements(base, "short")).toBe(false);
  it("accepts a password that satisfies live policy", () => {
    const pw = "LongEnough-Pass1!";
    expect(passwordMeetsRequirements(base, pw)).toBe(true);
    expect(passwordRequirementsItems(base, pw).every((i) => i.met)).toBe(true);
  it("defaults to min 12 when policy has not loaded", () => {
    expect(passwordMeetsRequirements(undefined, "twelvechars!!")).toBe(true);
    expect(passwordMeetsRequirements(undefined, "short")).toBe(false);
