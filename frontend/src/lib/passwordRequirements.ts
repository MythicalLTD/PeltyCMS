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
