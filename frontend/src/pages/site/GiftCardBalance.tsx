import { useState } from "react";
import { useMutation } from "@tanstack/react-query";
import { GiftIcon } from "@phosphor-icons/react";
import { Link } from "react-router";
import { FormError } from "@/components/Field";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "@/components/ui/card";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { api, ApiError } from "@/lib/api";
import { formatDate, formatMoney } from "@/lib/billing/billing";
import { useI18n } from "@/lib/i18n";
import type { TranslationKey } from "@/lib/i18n-core";

export interface GiftBalance {
  status: "active" | "redeemed" | "expired";
  currency: string;
  balance: string;
  expires_at: string | null;
}

function balanceError(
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

/** Embeddable gift card balance lookup (does not redeem). */
export function GiftCardBalanceBox({ inputId = "gift-code" }: { inputId?: string }) {
  const { t, tCode, lang } = useI18n();
  const [code, setCode] = useState("");
  const check = useMutation({
    mutationFn: (submitted: string) =>
      api<GiftBalance>("/public/gift-cards/balance", { method: "POST", body: { code: submitted } }),
  });
  const err = balanceError(check.error, t, tCode);
  const b = check.data;
  return (
    <Card>
      <CardHeader>
        <CardTitle className="flex items-center gap-2"><GiftIcon aria-hidden />{t("gift.check_title")}</CardTitle>
        <CardDescription>{t("gift.check_hint")}</CardDescription>
      </CardHeader>
      <CardContent className="grid gap-4">
        <form
          className="grid gap-2"
          onSubmit={(e) => {
            e.preventDefault();
            const c = code.trim();
            if (c) check.mutate(c);
          }}
        >
          <Label htmlFor={inputId}>{t("gift.code")}</Label>
          <div className="flex gap-2">
            <Input
              id={inputId}
              className="font-mono uppercase"
              autoComplete="off"
              value={code}
              onChange={(e) => {
                setCode(e.target.value);
                if (check.data || check.error) check.reset();
              }}
              placeholder="XXXX-XXXX-XXXX-XXXX"
            />
            <Button type="submit" disabled={check.isPending || !code.trim()}>{t("gift.check")}</Button>
          </div>
        </form>
        <FormError message={err} />
        {b && (
          <section aria-label={t("gift.balance")} className="grid gap-2 rounded-lg border p-4">
            <div className="flex items-center justify-between gap-2">
              <span className="text-sm text-muted-foreground">{t("gift.balance")}</span>
              <Badge variant={b.status === "active" ? "default" : "outline"}>{t(`gift.status_${b.status}`)}</Badge>
            </div>
            <p className="text-3xl font-semibold tabular-nums">{formatMoney(b.balance, b.currency, lang)}</p>
            {b.expires_at && <p className="text-xs text-muted-foreground">{t("gift.expires")}: {formatDate(b.expires_at, lang)}</p>}
            {b.status === "active" && (
              <Button asChild variant="outline" className="w-fit"><Link to="/billing">{t("gift.redeem")}</Link></Button>
            )}
          </section>
        )}
      </CardContent>
    </Card>
  );
}

/** Public gift card balance check page at `/gift-card`. */
export function GiftCardBalancePage() {
  return (
    <div className="mx-auto flex w-full max-w-md flex-col gap-4 py-6">
      <GiftCardBalanceBox />
    </div>
  );
}
import { api } from "@/lib/api";
import {
  GiftBalanceResult,
  giftBalanceError,
  normalizeGiftCode,
  type GiftBalance,
} from "@/lib/billing/giftBalance";
export type { GiftBalance };
export { GiftBalanceResult, giftBalanceError, normalizeGiftCode };
  const { t, tCode } = useI18n();
  const err = giftBalanceError(check.error, t, tCode);
              maxLength={19}
                setCode(normalizeGiftCode(e.target.value));
            <Button type="submit" disabled={check.isPending || code.length !== 19}>{t("gift.check")}</Button>
          <div className="grid gap-3">
            <GiftBalanceResult b={b} />
              <Button asChild variant="outline" className="w-fit">
                <Link to="/billing">{t("gift.redeem")}</Link>
              </Button>
