import { api } from "@/lib/api";
import type { TranslationKey } from "@/lib/i18n-core";

export type PasswordRequirements = {
  min_length: number;
  require_upper: boolean;
  require_lower: boolean;
  require_digit: boolean;
  require_symbol: boolean;
};

export async function fetchPasswordRequirements(): Promise<PasswordRequirements> {
  return api<PasswordRequirements>("/auth/password-requirements");
}

/** Build a short human hint from live policy (falls back to static copy). */
export function passwordRequirementsHint(
  r: PasswordRequirements | undefined,
  fallback: string,
  t: (key: TranslationKey, vars?: Record<string, string | number>) => string,
): string {
  if (!r) return fallback;
  const parts = [t("field.password_min_len", { n: r.min_length })];
  if (r.require_upper) parts.push(t("field.password_need_upper"));
  if (r.require_lower) parts.push(t("field.password_need_lower"));
  if (r.require_digit) parts.push(t("field.password_need_digit"));
  if (r.require_symbol) parts.push(t("field.password_need_symbol"));
  return parts.join(" · ");
}
/** Public password policy returned by `GET /auth/password/requirements`. */
  password_min_length: number;
export const DEFAULT_PASSWORD_REQUIREMENTS: PasswordRequirements = {
  password_min_length: 12,
  require_upper: false,
  require_lower: false,
  require_digit: false,
  require_symbol: false,
export type PasswordStrength = "weak" | "fair" | "good" | "strong";
/** Rough strength label (matches setup wizard heuristics). */
export function passwordStrength(pw: string): PasswordStrength {
  const classes = [
    [...pw].some((c) => c >= "a" && c <= "z"),
    [...pw].some((c) => c >= "A" && c <= "Z"),
    [...pw].some((c) => c >= "0" && c <= "9"),
    [...pw].some((c) => !/[a-zA-Z0-9]/.test(c)),
  ].filter(Boolean).length;
  const n = [...pw].length;
  if (n >= 20 && classes >= 3) return "strong";
  if (n >= 14 && classes >= 3) return "good";
  if (n >= 12 && classes >= 2) return "fair";
  return "weak";
export type PasswordRuleId = "length" | "upper" | "lower" | "digit" | "symbol";
export type PasswordRuleCheck = { id: PasswordRuleId; ok: boolean; required: boolean };
/** Live checklist against the configured policy (required rules first). */
export function passwordRuleChecks(pw: string, req: PasswordRequirements): PasswordRuleCheck[] {
  const hasUpper = [...pw].some((c) => c >= "A" && c <= "Z");
  const hasLower = [...pw].some((c) => c >= "a" && c <= "z");
  const hasDigit = [...pw].some((c) => c >= "0" && c <= "9");
  const hasSymbol = [...pw].some((c) => !/[a-zA-Z0-9\s]/.test(c));
  const checks: PasswordRuleCheck[] = [
    { id: "length", ok: [...pw].length >= req.password_min_length, required: true },
    { id: "upper", ok: hasUpper, required: req.require_upper },
    { id: "lower", ok: hasLower, required: req.require_lower },
    { id: "digit", ok: hasDigit, required: req.require_digit },
    { id: "symbol", ok: hasSymbol, required: req.require_symbol },
  ];
  return checks.filter((c) => c.required || c.id === "length");
export function passwordMeetsRequirements(pw: string, req: PasswordRequirements): boolean {
  return passwordRuleChecks(pw, req).every((c) => !c.required || c.ok);
export function strengthPercent(level: PasswordStrength): number {
  return { weak: 25, fair: 50, good: 75, strong: 100 }[level];
