/** Public password policy returned by `GET /auth/password/requirements`. */
export type PasswordRequirements = {
  password_min_length: number;
  require_upper: boolean;
  require_lower: boolean;
  require_digit: boolean;
  require_symbol: boolean;
};

export const DEFAULT_PASSWORD_REQUIREMENTS: PasswordRequirements = {
  password_min_length: 12,
  require_upper: false,
  require_lower: false,
  require_digit: false,
  require_symbol: false,
};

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
}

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
}

export function passwordMeetsRequirements(pw: string, req: PasswordRequirements): boolean {
  return passwordRuleChecks(pw, req).every((c) => !c.required || c.ok);
}

export function strengthPercent(level: PasswordStrength): number {
  return { weak: 25, fair: 50, good: 75, strong: 100 }[level];
}
