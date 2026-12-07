import { CheckCircleIcon, CircleIcon } from "@phosphor-icons/react";
import { useI18n } from "@/lib/i18n";
import {
  passwordRuleChecks,
  passwordStrength,
  strengthPercent,
  type PasswordRequirements,
  type PasswordStrength,
  type PasswordRuleId,
} from "@/lib/passwordRequirements";
import { cn } from "@/lib/utils";
import type { TranslationKey } from "@/lib/i18n-core";

const STRENGTH_BAR: Record<PasswordStrength, string> = {
  weak: "bg-destructive",
  fair: "bg-amber-500",
  good: "bg-sky-500",
  strong: "bg-success",
};

const RULE_KEYS: Record<Exclude<PasswordRuleId, "length">, TranslationKey> = {
  upper: "auth.password.rule.upper",
  lower: "auth.password.rule.lower",
  digit: "auth.password.rule.digit",
  symbol: "auth.password.rule.symbol",
};

/** Live strength meter + policy checklist for new-password fields. */
export function PasswordPolicyHints({ password, requirements }: { password: string; requirements: PasswordRequirements }) {
  const { t } = useI18n();
  const level = passwordStrength(password);
  const checks = passwordRuleChecks(password, requirements);
  const empty = password.length === 0;
  const value = empty ? 0 : strengthPercent(level);
  return (
    <div className="flex flex-col gap-2" data-testid="password-policy-hints">
      <div className="flex flex-col gap-1.5" aria-live="polite">
        <meter className="sr-only" min={0} max={100} low={40} high={75} optimum={100} value={value} aria-label={t("auth.password.strength_label")}>
          {empty ? "" : t(`auth.password.strength.${level}` as TranslationKey)}
        </meter>
        <div className="h-1.5 w-full overflow-hidden rounded-full bg-muted" aria-hidden>
          <div className={cn("h-full transition-all duration-200", empty ? "w-0" : STRENGTH_BAR[level])} style={{ width: `${value}%` }} />
        </div>
        {!empty && (
          <p className="text-xs text-muted-foreground" data-testid="password-strength">
            {t(`auth.password.strength.${level}` as TranslationKey)}
          </p>
        )}
      </div>
      <ul className="grid gap-1 text-xs text-muted-foreground" data-testid="password-policy-list">
        {checks.map((c) => {
          const label =
            c.id === "length"
              ? t("auth.password.rule.length", { n: requirements.password_min_length })
              : t(RULE_KEYS[c.id]);
          return (
            <li key={c.id} className={cn("flex items-center gap-1.5", password.length > 0 && c.ok && "text-success")}>
              {password.length > 0 && c.ok ? <CheckCircleIcon className="size-3.5 shrink-0" aria-hidden /> : <CircleIcon className="size-3.5 shrink-0 opacity-50" aria-hidden />}
              <span>{label}</span>
            </li>
          );
        })}
      </ul>
    </div>
  );
}
