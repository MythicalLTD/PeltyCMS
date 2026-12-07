import { api } from "@/lib/api";
import type { TranslationKey } from "@/lib/i18n-core";

export type PasswordRequirements = {
  min_length: number;
  require_upper: boolean;
  require_lower: boolean;
  require_digit: boolean;
  require_symbol: boolean;
};

export type PasswordRequirementItem = {
  id: string;
  labelKey: TranslationKey;
  vars?: Record<string, string | number>;
  met: boolean;
};

/** Matches pelty_auth::policy::SecurityPolicy::check_password symbol rule. */
function hasSymbol(password: string): boolean {
  return /[^\p{L}\p{N}\s]/u.test(password);
}

function hasUpper(password: string): boolean {
  return [...password].some((c) => /\p{L}/u.test(c) && c === c.toUpperCase() && c !== c.toLowerCase());
}

function hasLower(password: string): boolean {
  return [...password].some((c) => /\p{L}/u.test(c) && c === c.toLowerCase() && c !== c.toUpperCase());
}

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

/** Per-rule checklist for live feedback while typing a new password. */
export function passwordRequirementsItems(
  r: PasswordRequirements | undefined,
  password: string,
): PasswordRequirementItem[] {
  if (!r) return [];
  const items: PasswordRequirementItem[] = [
    {
      id: "min_length",
      labelKey: "field.password_min_len",
      vars: { n: r.min_length },
      met: password.length >= r.min_length,
    },
  ];
  if (r.require_upper) {
    items.push({
      id: "upper",
      labelKey: "field.password_need_upper",
      met: hasUpper(password),
    });
  }
  if (r.require_lower) {
    items.push({
      id: "lower",
      labelKey: "field.password_need_lower",
      met: hasLower(password),
    });
  }
  if (r.require_digit) {
    items.push({
      id: "digit",
      labelKey: "field.password_need_digit",
      met: /\d/.test(password),
    });
  }
  if (r.require_symbol) {
    items.push({
      id: "symbol",
      labelKey: "field.password_need_symbol",
      met: hasSymbol(password),
    });
  }
  return items;
}

export function passwordMeetsRequirements(
  r: PasswordRequirements | undefined,
  password: string,
): boolean {
  if (!r) return password.length >= 12;
  return passwordRequirementsItems(r, password).every((i) => i.met);
}
