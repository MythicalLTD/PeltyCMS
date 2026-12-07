import { Badge } from "@/components/ui/badge";
import { ApiError } from "@/lib/api";
import { formatDate, formatMoney } from "@/lib/billing/billing";
import { useI18n } from "@/lib/i18n";
import type { TranslationKey } from "@/lib/i18n-core";

export interface GiftBalance {
  status: "active" | "redeemed" | "expired";
  currency: string;
  balance: string;
  expires_at: string | null;
}

/** Normalise a typed gift card code (spaces, lower-case). */
export function normalizeGiftCode(v: string) {
  return v.toUpperCase().replace(/[^A-Z0-9]/g, "").replace(/(.{4})(?=.)/g, "$1-");
}

/** Map balance API errors to a client-facing message. */
export function giftBalanceError(
  err: unknown,
  t: (key: TranslationKey, vars?: Record<string, string | number>) => string,
  tCode: (c: string) => string,
): string | null {
  if (!err) return null;
  if (err instanceof ApiError) {
    if (err.status === 404) return t("error.gift_card_invalid");
    return tCode(err.code);
  }
  return t("error.internal");
}

/** Result panel for public check and redeem preview. */
export function GiftBalanceResult({ b }: { b: GiftBalance }) {
  const { t, lang } = useI18n();
  return (
    <section aria-label={t("gift.balance")} className="grid gap-2 rounded-lg border p-4" data-testid="gift-balance-result">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <span className="text-sm text-muted-foreground">{t("gift.balance")}</span>
        <div className="flex flex-wrap items-center gap-2">
          <Badge variant="outline" data-testid="gift-balance-currency">{b.currency}</Badge>
          <Badge variant={b.status === "active" ? "default" : "outline"}>{t(`gift.status_${b.status}`)}</Badge>
        </div>
      </div>
      <p className="text-3xl font-semibold tabular-nums">{formatMoney(b.balance, b.currency, lang)}</p>
      {b.expires_at && (
        <p className="text-xs text-muted-foreground">{t("gift.expires")}: {formatDate(b.expires_at, lang)}</p>
      )}
    </section>
  );
}
