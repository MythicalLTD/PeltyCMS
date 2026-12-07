import type { TranslationKey } from "@/lib/i18n-core";

/** Human-readable label for one order status history row. */
export function orderStatusTransitionLabel(
  from: string | null,
  to: string,
  t: (key: TranslationKey, vars?: Record<string, string | number>) => string,
  tCode: (key: string) => string,
): string {
  const toLabel = tCode(`status.${to}`);
  if (!from) return t("admin_orders.status_placed", { status: toLabel });
  return t("admin_orders.status_changed", {
    from: tCode(`status.${from}`),
    to: toLabel,
  });
}
