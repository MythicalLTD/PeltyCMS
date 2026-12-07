import { CopyIcon } from "@phosphor-icons/react";
import { Link } from "react-router";
import { useQuery } from "@tanstack/react-query";
import { toast } from "sonner";
import { EmptyState } from "@/components/EmptyState";
import { LoadError } from "@/components/LoadError";
import { PageHeader } from "@/components/PageHeader";
import { StatusBadge } from "@/components/StatusBadge";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "@/components/ui/card";
import { Skeleton } from "@/components/ui/skeleton";
import { api } from "@/lib/api";
import { formatDate, formatMoney } from "@/lib/billing/billing";
import { useI18n } from "@/lib/i18n";
import { RedeemGiftCardDialog, type GiftCard } from "@/pages/admin/billing/GiftCards";

type Purchased = { card: GiftCard; product: string; code: string | null };

/** Client: gift cards bought on the store, with codes to copy or redeem. */
export function PurchasedGiftCardsPage() {
  const { t, lang } = useI18n();
  const list = useQuery({
    queryKey: ["client", "gift-cards", "purchased"],
    queryFn: () => api<{ items: Purchased[] }>("/client/gift-cards/purchased"),
  });
  const copy = (code: string) => void navigator.clipboard.writeText(code).then(() => toast.success(t("gift.copied")));
  if (list.isError && !list.data) return <LoadError retry={() => void list.refetch()} />;
  if (!list.data) return <Skeleton className="h-48 w-full" />;
  return (
    <div className="flex flex-col gap-6">
      <PageHeader
        title={t("gift.my_title")}
        description={t("gift.my_description")}
        actions={
          <div className="flex flex-wrap gap-2">
            <RedeemGiftCardDialog />
            <Button asChild size="sm" variant="ghost"><Link to="/gift-card">{t("gift.check_link")}</Link></Button>
          </div>
        }
      />
      {list.data.items.length === 0 ? <EmptyState title={t("gift.my_empty")} /> : (
        <div className="grid gap-3 md:grid-cols-2">
          {list.data.items.map(({ card, product, code }) => (
            <Card key={card.id}>
              <CardHeader>
                <CardTitle className="text-base">{product || t("gift.code")}</CardTitle>
                <CardDescription className="flex flex-wrap items-center gap-2">
                  <StatusBadge status={card.status} />
                  <Badge variant="outline">{card.currency}</Badge>
                  <Badge variant="outline">{formatMoney(card.amount, card.currency, lang)}</Badge>
                  {card.expires_at && <span>{t("gift.expires")}: {formatDate(card.expires_at, lang)}</span>}
                </CardDescription>
              </CardHeader>
              <CardContent className="flex flex-col gap-2 text-sm">
                <div className="flex items-baseline justify-between gap-2">
                  <span className="text-muted-foreground">{t("gift.remaining")}</span>
                  <span className="text-lg font-semibold tabular-nums" data-testid="gift-remaining">
                    {formatMoney(card.balance, card.currency, lang)}
                  </span>
                </div>
                <div className="flex items-center gap-2">
                  <code className="flex-1 break-all rounded bg-muted px-2 py-1 font-mono">{code ?? `••••-${card.code_last4}`}</code>
                  {code && <Button size="sm" variant="ghost" aria-label={t("gift.copy")} onClick={() => copy(code)}><CopyIcon aria-hidden /></Button>}
                </div>
                {!code && card.status === "active" && <p className="text-muted-foreground">{t("gift.code_unavailable")}</p>}
              </CardContent>
            </Card>
          ))}
        </div>
      )}
    </div>
  );
}
