import { useQueries, useQuery } from "@tanstack/react-query";
import { Link } from "react-router";
import { PlusIcon, SparkleIcon } from "@phosphor-icons/react";
import { toast } from "sonner";
import { Button } from "@/components/ui/button";
import { Card, CardContent, CardHeader, CardTitle } from "@/components/ui/card";
import { ProductArt } from "@/components/store/ProductArt";
import { api, ApiError } from "@/lib/api";
import { formatMoney } from "@/lib/billing/billing";
import { useI18n } from "@/lib/i18n";
import { cartSuggestions, type Recommendations } from "@/lib/store/cart";
import { quickAddCycle } from "@/lib/store/game";
import { fromPrice, useStoreCart, type StoreCart } from "@/lib/store/storefront";
import type { CatalogProduct } from "@/pages/client/services/Order";

/** Unique cart packages whose cross-sells are looked up (bounded request count). */
const MAX_LOOKUPS = 5;

/**
 * "You might also like" on the cart (setting `cart_suggestions` of the game
 * store): cross-sells of the packages in the cart, set per package under
 * Catalog → Bundles. Hidden when there is nothing to suggest.
 */
export function CartSuggestions({ cart }: { cart: StoreCart }) {
  const { t, tCode, lang } = useI18n();
  const { save } = useStoreCart();
  const currency = cart.currency;
  const ids = [...new Set(cart.items.map((l) => l.product_id))].slice(0, MAX_LOOKUPS);
  const recs = useQueries({
    queries: ids.map((id) => ({
      queryKey: ["catalog", "recs", id],
      queryFn: () => api<Recommendations>(`/catalog/products/${id}/recommendations`),
      staleTime: 60_000,
    })),
  });
  const catalog = useQuery({
    queryKey: ["catalog", currency ?? ""],
    queryFn: () => api<{ products: CatalogProduct[] }>(`/catalog${currency ? `?currency=${encodeURIComponent(currency)}` : ""}`),
  });
  const byId = new Map((catalog.data?.products ?? []).map((p) => [p.id, p]));
  const picks = cartSuggestions(recs.map((r) => r.data), cart.items, 6)
    .map((id) => byId.get(id))
    .filter((p): p is CatalogProduct => !!p && !!fromPrice(p.prices, currency))
    .slice(0, 3);
  if (picks.length === 0) return null;

  const add = (p: CatalogProduct, cycle: string) => save.mutate(
    { ...cart, items: [...cart.items, { product_id: p.id, cycle, config: {}, addons: [] }], locale: lang },
    {
      onSuccess: () => toast.success(t("game.added", { name: p.name })),
      onError: (e) => toast.error(e instanceof ApiError ? tCode(e.code) : t("error.internal")),
    },
  );

  return (
    <Card data-testid="cart-suggestions">
      <CardHeader><CardTitle className="flex items-center gap-2 text-base"><SparkleIcon aria-hidden className="text-primary" />{t("cart_suggest.title")}</CardTitle></CardHeader>
      <CardContent className="grid gap-3 sm:grid-cols-3">
        {picks.map((p) => {
          const quick = quickAddCycle(p, currency);
          const from = fromPrice(p.prices, currency)!;
          const price = formatMoney(from.amount, currency, lang);
          return (
            <div key={p.id} className="flex min-w-0 flex-col gap-2 rounded-md border p-3">
              <div className="aspect-video overflow-hidden rounded border"><ProductArt src={p.image_url} name={p.name} /></div>
              <Link to={`/store/p/${p.id}`} className="truncate text-sm font-medium hover:underline">{p.name}</Link>
              <span className="text-sm tabular-nums text-muted-foreground">{quick ? price : t("order.from", { price })}</span>
              {quick ? (
                <Button size="sm" variant="outline" disabled={save.isPending} onClick={() => add(p, quick)}><PlusIcon aria-hidden />{t("cart.add")}</Button>
              ) : (
                <Button size="sm" variant="outline" asChild><Link to={`/store/p/${p.id}`}>{t("store.configure")}</Link></Button>
              )}
            </div>
          );
        })}
      </CardContent>
    </Card>
  );
}
