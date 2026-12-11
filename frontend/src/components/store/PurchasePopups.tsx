import { useEffect, useState } from "react";
import { ShoppingBagIcon, XIcon } from "@phosphor-icons/react";
import { Button } from "@/components/ui/button";
import { useI18n } from "@/lib/i18n";
import type { TranslationKey } from "@/lib/i18n-core";
import { agoBucket, type RecentPurchase } from "@/lib/storefront";

const HIDDEN_KEY = "pelty.store.popups_hidden";
/** First notice after this delay, then one every CYCLE_MS, each visible for SHOW_MS. */
const FIRST_MS = 6_000;
const CYCLE_MS = 14_000;
const SHOW_MS = 6_000;

function hiddenForSession(): boolean {
  try { return sessionStorage.getItem(HIDDEN_KEY) === "1"; } catch { return false; }
}

/**
 * "X just bought Y" notices on the game store (setting `purchase_popups`).
 * Flat card in the bottom-left corner, one purchase at a time; the visitor can
 * close it for the rest of the session. Purchases come from the public store
 * layout (same names as the Recent payments widget).
 */
export function PurchasePopups({ items }: { items: RecentPurchase[] }) {
  const { t } = useI18n();
  const [index, setIndex] = useState(-1);
  const [hidden, setHidden] = useState(hiddenForSession);
  const count = items.length;

  useEffect(() => {
    if (hidden || count === 0) return;
    let n = 0;
    let hideTimer: ReturnType<typeof setTimeout> | undefined;
    const show = () => {
      setIndex(n % count);
      n += 1;
      hideTimer = setTimeout(() => setIndex(-1), SHOW_MS);
    };
    const first = setTimeout(show, FIRST_MS);
    const cycle = setInterval(show, CYCLE_MS);
    return () => { clearTimeout(first); clearInterval(cycle); if (hideTimer) clearTimeout(hideTimer); };
  }, [hidden, count]);

  const p = index >= 0 ? items[index] : undefined;
  if (hidden || !p) return null;
  const first = p.products[0] ?? "";
  const product = p.products.length > 1 ? t("popups.products_more", { name: first, n: p.products.length - 1 }) : first;
  const ago = agoBucket(p.paid_at);
  const when = ago.unit === "now" ? t("popups.just_now") : t(`popups.ago_${ago.unit}` as TranslationKey, { n: ago.n });
  const close = () => {
    try { sessionStorage.setItem(HIDDEN_KEY, "1"); } catch { /* private mode */ }
    setHidden(true);
  };
  return (
    <output aria-live="polite" data-testid="purchase-popup"
      className="fixed bottom-4 left-4 z-40 flex w-[min(22rem,calc(100vw-2rem))] items-start gap-3 rounded-lg border bg-card p-3 text-card-foreground">
      <span className="flex size-9 shrink-0 items-center justify-center rounded-md border bg-muted"><ShoppingBagIcon aria-hidden className="size-5 text-primary" /></span>
      <div className="min-w-0 flex-1 text-sm">
        <p className="truncate"><span className="font-semibold">{p.name}</span> {t("popups.bought")}</p>
        <p className="truncate font-medium text-primary">{product}</p>
        <p className="text-xs text-muted-foreground">{when}</p>
      </div>
      <Button size="icon" variant="ghost" className="size-7 shrink-0" aria-label={t("popups.hide")} onClick={close}><XIcon aria-hidden /></Button>
    </output>
  );
}
