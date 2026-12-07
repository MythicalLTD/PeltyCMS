import { useState } from "react";
import { useMutation } from "@tanstack/react-query";
import { GiftIcon } from "@phosphor-icons/react";
import { Link } from "react-router";
import { FormError } from "@/components/Field";
import { Button } from "@/components/ui/button";
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "@/components/ui/card";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { api } from "@/lib/api";
import {
  GiftBalanceResult,
  giftBalanceError,
  normalizeGiftCode,
  type GiftBalance,
} from "@/lib/billing/giftBalance";
import { useI18n } from "@/lib/i18n";

export type { GiftBalance };
export { GiftBalanceResult, giftBalanceError, normalizeGiftCode };

/** Embeddable gift card balance lookup (does not redeem). */
export function GiftCardBalanceBox({ inputId = "gift-code" }: { inputId?: string }) {
  const { t, tCode } = useI18n();
  const [code, setCode] = useState("");
  const check = useMutation({
    mutationFn: (submitted: string) =>
      api<GiftBalance>("/public/gift-cards/balance", { method: "POST", body: { code: submitted } }),
  });
  const err = giftBalanceError(check.error, t, tCode);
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
              maxLength={19}
              value={code}
              onChange={(e) => {
                setCode(normalizeGiftCode(e.target.value));
                if (check.data || check.error) check.reset();
              }}
              placeholder="XXXX-XXXX-XXXX-XXXX"
            />
            <Button type="submit" disabled={check.isPending || code.length !== 19}>{t("gift.check")}</Button>
          </div>
        </form>
        <FormError message={err} />
        {b && (
          <div className="grid gap-3">
            <GiftBalanceResult b={b} />
            {b.status === "active" && (
              <Button asChild variant="outline" className="w-fit">
                <Link to="/billing">{t("gift.redeem")}</Link>
              </Button>
            )}
          </div>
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
