import type { MassAction } from "@/components/admin/MassBar";
import type { TranslationKey } from "@/lib/i18n-core";

const WITH_REASON = new Set(["suspend", "unsuspend", "terminate", "cancel", "cancel_end_of_period"]);

/** Mass actions for Admin → Services (WHMCS “With selected…”). */
export function serviceMassActions(
  t: (key: TranslationKey, vars?: Record<string, string | number>) => string,
  tCode: (key: string) => string,
): MassAction[] {
  const lifecycle = (key: string): MassAction => ({
    key,
    label: key === "cancel_end_of_period" ? t("mass.cancel_end_of_period") : tCode(`action.${key}`),
    optionalReason: WITH_REASON.has(key),
  });
  return (["suspend", "unsuspend", "terminate", "cancel", "cancel_end_of_period"] as const).map(lifecycle);
}

/** Request body for `POST /admin/mass/services`. */
export function serviceMassBody(action: MassAction, ids: string[], reason: string): unknown {
  const trimmed = reason.trim();
  return {
    ids,
    action: action.action ?? action.key,
    ...(trimmed ? { value: trimmed } : {}),
  };
}