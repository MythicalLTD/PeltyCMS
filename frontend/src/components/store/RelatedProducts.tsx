import { Link } from "react-router";
import { PlusIcon } from "@phosphor-icons/react";
import { Button } from "@/components/ui/button";
import { Card, CardContent, CardHeader, CardTitle } from "@/components/ui/card";
import { ProductArt } from "@/components/store/ProductArt";
import { formatMoney } from "@/lib/billing/billing";
import { useI18n } from "@/lib/i18n";
import { fromPrice } from "@/lib/store/storefront";
import type { CatalogProduct } from "@/pages/client/services/Order";

/** Storefront / cart cross-sell cards with art, price, and an action. */
export function RelatedProducts({
  title,
  products,
  currency,
  onAdd,
  linkTo,
}: {
  title: string;
  products: CatalogProduct[];
  currency: string;
  /** When set, shows an add button; otherwise links to the package page. */
  onAdd?: (p: CatalogProduct) => void;
  linkTo?: (p: CatalogProduct) => string;
}) {
  const { t, lang } = useI18n();
  if (products.length === 0) return null;
  return (
    <Card data-testid="related-products">
      <CardHeader><CardTitle>{title}</CardTitle></CardHeader>
      <CardContent className="grid gap-3 *:min-w-0 sm:grid-cols-2 lg:grid-cols-3">
        {products.map((p) => {
          const from = fromPrice(p.prices, currency);
          const href = linkTo?.(p) ?? `/store/p/${p.id}`;
          return (
            <div key={p.id} className="flex flex-col gap-2 rounded-md border p-3 text-sm" data-testid="related-product">
              <div className="aspect-[16/9] overflow-hidden rounded-md border bg-muted">
                <ProductArt src={p.image_url} name={p.name} compact />
              </div>
              <span className="font-medium">{p.name}</span>
              {from && <span className="text-muted-foreground">{t("order.from", { price: formatMoney(from.amount, currency, lang) })}</span>}
              {onAdd
                ? <Button size="sm" variant="outline" className="mt-auto self-start" onClick={() => onAdd(p)}><PlusIcon aria-hidden />{t("cart.add")}</Button>
                : <Button asChild size="sm" variant="outline" className="mt-auto self-start"><Link to={href}>{t("store.configure")}</Link></Button>}
            </div>
          );
        })}
      </CardContent>
    </Card>
  );
}
/** Storefront / cart / checkout cross-sell cards with art, price, and an action. */
