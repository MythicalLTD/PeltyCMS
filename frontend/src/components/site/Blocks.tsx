import { Link } from "react-router";
import { useQuery } from "@tanstack/react-query";
import {
  CaretDownIcon, CarIcon, CheckIcon, CloudIcon, CoinsIcon, CpuIcon, CrownIcon, DatabaseIcon, DiamondIcon, FireIcon, GameControllerIcon, GiftIcon, GlobeIcon,
  HardDrivesIcon, HeadsetIcon, HeartIcon, HouseIcon, KeyIcon, LifebuoyIcon, LightningIcon, LockIcon, MegaphoneIcon, PackageIcon, QuotesIcon, RocketIcon,
  ShieldCheckIcon, SparkleIcon, StarIcon, SwordIcon, TrophyIcon, GaugeIcon, UsersIcon, WrenchIcon, type Icon,
} from "@phosphor-icons/react";
import { Countdown, useSecondsLeft } from "@/components/store/Countdown";
import { Button } from "@/components/ui/button";
import { Badge } from "@/components/ui/badge";
import { Card, CardContent } from "@/components/ui/card";
import { api } from "@/lib/api";
import { useI18n } from "@/lib/i18n";
import { arr, cells, cyclesOf, isInternal, safeHref, str, type Block } from "@/lib/admin/site";
import { useState } from "react";
import { fromPrice } from "@/lib/store/storefront";
import type { CatalogProduct } from "@/pages/client/services/Order";
import { useStoreCurrency } from "@/pages/store/Store";
import { cn } from "@/lib/utils";

export const BLOCK_ICONS: Record<string, Icon> = {
  Lightning: LightningIcon, ShieldCheck: ShieldCheckIcon, Lifebuoy: LifebuoyIcon, Rocket: RocketIcon, Cloud: CloudIcon, Cpu: CpuIcon,
  Database: DatabaseIcon, GameController: GameControllerIcon, Globe: GlobeIcon, HardDrives: HardDrivesIcon, Headset: HeadsetIcon,
  Lock: LockIcon, Gauge: GaugeIcon, Users: UsersIcon, Check: CheckIcon,
  Megaphone: MegaphoneIcon, Gift: GiftIcon, Trophy: TrophyIcon, Star: StarIcon, Sword: SwordIcon, Crown: CrownIcon, Car: CarIcon, House: HouseIcon,
  Heart: HeartIcon, Sparkle: SparkleIcon, Fire: FireIcon, Key: KeyIcon, Coins: CoinsIcon, Diamond: DiamondIcon, Package: PackageIcon, Wrench: WrenchIcon,
};

function SmartLink({ href, children, variant = "default", size = "lg" }: { href: unknown; children: React.ReactNode; variant?: "default" | "outline" | "ghost"; size?: "default" | "lg" }) {
  const h = safeHref(href);
  if (!h) return null;
  return (
    <Button asChild variant={variant} size={size}>
      {isInternal(h) ? <Link to={h}>{children}</Link> : <a href={h} rel="noopener noreferrer">{children}</a>}
    </Button>
  );
}

function Section({ children, className, id }: { children: React.ReactNode; className?: string; id?: string }) {
  return <section id={id} className={cn("mx-auto w-full max-w-6xl scroll-mt-20 px-4 py-12 md:py-16", className)}>{children}</section>;
}

function Heading({ title, subtitle }: { title: string; subtitle?: string }) {
  if (!title && !subtitle) return null;
  return (
    <div className="mx-auto mb-8 flex max-w-2xl flex-col gap-2 text-center">
      {title && <h2 className="store-heading text-2xl font-bold tracking-tight text-balance md:text-3xl">{title}</h2>}
      {subtitle && <p className="text-muted-foreground text-pretty">{subtitle}</p>}
    </div>
  );
}

function Hero({ p }: { p: Record<string, unknown> }) {
  const img = safeHref(p.image);
  return (
    <section className="border-b bg-muted/30">
      <div className="mx-auto grid w-full max-w-6xl items-center gap-8 px-4 py-14 md:grid-cols-2 md:py-24">
        <div className="flex min-w-0 flex-col items-start gap-4">
          {str(p.eyebrow) && <Badge variant="outline" className="rounded-full px-3 py-1">{str(p.eyebrow)}</Badge>}
          <h1 className="text-3xl font-bold tracking-tight text-balance md:text-5xl">{str(p.title)}</h1>
          {str(p.subtitle) && <p className="max-w-xl text-lg text-muted-foreground text-pretty">{str(p.subtitle)}</p>}
          <div className="flex flex-wrap gap-2 pt-2">
            {str(p.primary_label) && <SmartLink href={p.primary_href}>{str(p.primary_label)}</SmartLink>}
            {str(p.secondary_label) && <SmartLink href={p.secondary_href} variant="outline">{str(p.secondary_label)}</SmartLink>}
          </div>
        </div>
        {img ? (
          <img src={img} alt="" className="w-full rounded-xl border shadow-sm" />
        ) : (
          <div className="hidden justify-center md:flex"><img src="/brand/pelty-mascot-transparent.png" alt="" className="max-h-72 object-contain" /></div>
        )}
      </div>
    </section>
  );
}

function Features({ p }: { p: Record<string, unknown> }) {
  const cols = Number(p.columns) === 2 ? "md:grid-cols-2" : Number(p.columns) === 4 ? "md:grid-cols-2 lg:grid-cols-4" : "md:grid-cols-3";
  return (
    <Section>
      <Heading title={str(p.title)} subtitle={str(p.subtitle)} />
      <div className={cn("grid gap-4", cols)}>
        {arr<Record<string, unknown>>(p.items).map((it, i) => {
          const I = BLOCK_ICONS[str(it.icon)];
          return (
            <Card key={i} className="shadow-xs">
              <CardContent className="flex flex-col gap-3">
                {I && (
                  <span className="flex size-10 items-center justify-center rounded-md border bg-primary/10 text-primary"><I className="size-5" aria-hidden /></span>
                )}
                <p className="font-semibold">{str(it.title)}</p>
                <p className="text-sm text-muted-foreground">{str(it.text)}</p>
              </CardContent>
            </Card>
          );
        })}
      </div>
    </Section>
  );
}

interface Catalog { groups: { id: string; name: string; slug: string }[]; products: (CatalogProduct & { slug: string })[] }

export function money(amount: string, currency: string, lang: string) {
  try { return new Intl.NumberFormat(lang, { style: "currency", currency }).format(Number(amount)); } catch { return `${amount} ${currency}`; }
}

function Pricing({ p }: { p: Record<string, unknown> }) {
  const { t, tCode, lang } = useI18n();
  const { currency: picked } = useStoreCurrency();
  const { data } = useQuery({
    queryKey: ["catalog", picked],
    queryFn: () => api<Catalog>(`/catalog?currency=${encodeURIComponent(picked)}`),
  });
  const group = str(p.group);
  const gid = data?.groups.find((g) => g.slug === group || g.id === group)?.id;
  const products = (data?.products ?? []).filter((x) => !group || x.group_id === gid).slice(0, 8);
  const highlight = Number(p.highlight ?? -1);
  const currency = picked || data?.products[0]?.prices[0]?.currency || "EUR";
  return (
    <Section>
      <Heading title={str(p.title)} subtitle={str(p.subtitle)} />
      {products.length === 0 ? <p className="text-center text-sm text-muted-foreground">{t("site.no_plans")}</p> : (
        <div className="grid gap-4 sm:grid-cols-2 lg:grid-cols-3">
          {products.map((pr, i) => {
            const price = fromPrice(pr.prices, currency);
            const hot = i === highlight;
            const bullets = pr.description.split("\n").map((l) => l.replace(/^[-*•]\s*/, "").trim()).filter(Boolean).slice(0, 6);
            return (
              <Card key={pr.id} className={cn("relative shadow-xs", hot && "border-primary ring-1 ring-primary")}>
                <CardContent className="flex h-full flex-col gap-4">
                  <div className="flex items-center justify-between gap-2">
                    <p className="font-semibold">{pr.name}</p>
                    {hot && <Badge>{t("site.popular")}</Badge>}
                  </div>
                  {price && (
                    <p className="flex items-baseline gap-1">
                      <span className="text-3xl font-bold tabular-nums">{money(price.amount, price.currency, lang)}</span>
                      <span className="text-sm text-muted-foreground">/ {tCode(`cycle.${price.cycle}`)}</span>
                    </p>
                  )}
                  <ul className="flex flex-col gap-2 text-sm">
                    {bullets.map((b, j) => <li key={j} className="flex gap-2"><CheckIcon className="mt-0.5 size-4 shrink-0 text-primary" aria-hidden />{b}</li>)}
                  </ul>
                  <Button asChild className="mt-auto" variant={hot ? "default" : "outline"}><Link to={`/store/p/${pr.id}`}>{t("site.order_now")}</Link></Button>
                </CardContent>
              </Card>
            );
          })}
        </div>
      )}
    </Section>
  );
}

function Faq({ p }: { p: Record<string, unknown> }) {
  return (
    <Section className="max-w-3xl">
      <Heading title={str(p.title)} />
      <div className="divide-y rounded-lg border">
        {arr<Record<string, unknown>>(p.items).map((it, i) => (
          <details key={i} className="group px-4 py-3">
            <summary className="flex cursor-pointer list-none items-center justify-between gap-4 font-medium">
              {str(it.q)}<CaretDownIcon className="size-4 shrink-0 transition-transform group-open:rotate-180" aria-hidden />
            </summary>
            <p className="pt-2 text-sm text-muted-foreground whitespace-pre-line">{str(it.a)}</p>
          </details>
        ))}
      </div>
    </Section>
  );
}

function Cta({ p }: { p: Record<string, unknown> }) {
  return (
    <Section>
      <div className="store-sale flex flex-col items-start gap-4 rounded-xl border bg-card p-6 shadow-xs md:flex-row md:items-center md:justify-between md:p-10">
        <div className="flex flex-col gap-1">
          <p className="store-heading text-xl font-bold tracking-tight md:text-2xl">{str(p.title)}</p>
          {str(p.text) && <p className="text-muted-foreground">{str(p.text)}</p>}
        </div>
        {str(p.label) && <SmartLink href={p.href}>{str(p.label)}</SmartLink>}
      </div>
    </Section>
  );
}

function Text({ p }: { p: Record<string, unknown> }) {
  return (
    <Section className="max-w-3xl">
      {str(p.title) && <h2 className="mb-4 text-2xl font-bold tracking-tight">{str(p.title)}</h2>}
      <p className="leading-relaxed text-muted-foreground whitespace-pre-line">{str(p.body)}</p>
    </Section>
  );
}

function ImageBlock({ p }: { p: Record<string, unknown> }) {
  const src = safeHref(p.src);
  if (!src) return null;
  return (
    <Section>
      <figure className="flex flex-col gap-2">
        <img src={src} alt={str(p.alt)} className="w-full rounded-xl border shadow-xs" loading="lazy" />
        {str(p.caption) && <figcaption className="text-center text-sm text-muted-foreground">{str(p.caption)}</figcaption>}
      </figure>
    </Section>
  );
}

function Stats({ p }: { p: Record<string, unknown> }) {
  const items = arr<Record<string, unknown>>(p.items);
  return (
    <section className="border-b">
      <div className="mx-auto grid w-full max-w-6xl grid-cols-2 gap-4 px-4 py-8 md:grid-cols-4">
        {items.map((it, i) => (
          <div key={i} className="flex flex-col items-center gap-1 text-center">
            <span className="text-2xl font-bold tabular-nums md:text-3xl">{str(it.value)}</span>
            <span className="text-sm text-muted-foreground">{str(it.label)}</span>
          </div>
        ))}
      </div>
    </section>
  );
}

/** Hand-picked products with a billing-cycle switch; buttons deep-link the cycle. */
function Products({ p }: { p: Record<string, unknown> }) {
  const { t, tCode, lang } = useI18n();
  const { currency: picked } = useStoreCurrency();
  const { data } = useQuery({
    queryKey: ["catalog", picked],
    queryFn: () => api<Catalog>(`/catalog?currency=${encodeURIComponent(picked)}`),
  });
  const ids = arr<string>(p.product_ids);
  const products = ids.map((id) => data?.products.find((x) => x.id === id || x.slug === id)).filter((x): x is NonNullable<typeof x> => !!x);
  const currency = picked || products[0]?.prices[0]?.currency || "EUR";
  const cycles = cyclesOf(products, currency);
  const [pick, setPick] = useState<string | null>(null);
  const want = pick ?? str(p.default_cycle);
  const cycle = cycles.includes(want) ? want : cycles[0] ?? "";
  const highlight = Number(p.highlight ?? -1);
  return (
    <Section id="plans">
      <Heading title={str(p.title)} subtitle={str(p.subtitle)} />
      {p.cycle_toggle !== false && cycles.length > 1 && (
        <div className="mb-8 flex justify-center">
          <fieldset className="inline-flex rounded-full border bg-muted p-1" data-testid="cycle-toggle">
            <legend className="sr-only">{t("billing.cycle")}</legend>
            {cycles.map((c) => (
              <label key={c} className={cn("cursor-pointer rounded-full px-4 py-1.5 text-sm", c === cycle ? "bg-background font-medium shadow-xs" : "text-muted-foreground")}>
                <input type="radio" name={`cycle-${ids.join("-")}`} className="sr-only" checked={c === cycle} onChange={() => setPick(c)} />{tCode(`cycle.${c}`)}
              </label>
            ))}
          </fieldset>
        </div>
      )}
      {products.length === 0 ? <p className="text-center text-sm text-muted-foreground">{t("site.no_plans")}</p> : (
        <div className={cn("grid gap-4 sm:grid-cols-2", products.length >= 3 && "lg:grid-cols-3", products.length >= 4 && "xl:grid-cols-4")}>
          {products.map((pr, i) => {
            const price = pr.prices.find((x) => x.currency === currency && x.cycle === cycle) ?? fromPrice(pr.prices, currency);
            const hot = i === highlight;
            const bullets = pr.description.split("\n").map((l) => l.replace(/^[-*•]\s*/, "").trim()).filter(Boolean).slice(0, 8);
            return (
              <Card key={pr.id} data-testid="landing-product" className={cn("relative shadow-xs", hot && "border-primary ring-1 ring-primary")}>
                <CardContent className="flex h-full flex-col gap-4">
                  <div className="flex items-center justify-between gap-2">
                    <p className="font-semibold">{pr.name}</p>
                    {hot && <Badge>{str(p.badge) || t("site.popular")}</Badge>}
                  </div>
                  {price && (
                    <div>
                      <p className="flex items-baseline gap-1">
                        <span className="text-3xl font-bold tabular-nums">{money(price.amount, price.currency, lang)}</span>
                        <span className="text-sm text-muted-foreground">/ {tCode(`cycle.${price.cycle}`)}</span>
                      </p>
                      {Number(price.setup_fee) > 0 && <p className="text-xs text-muted-foreground">+ {money(price.setup_fee, price.currency, lang)} {t("site.setup_fee")}</p>}
                    </div>
                  )}
                  <ul className="flex flex-col gap-2 text-sm">
                    {bullets.map((b, j) => <li key={j} className="flex gap-2"><CheckIcon className="mt-0.5 size-4 shrink-0 text-primary" aria-hidden />{b}</li>)}
                  </ul>
                  <Button asChild className="mt-auto" variant={hot ? "default" : "outline"}><Link to={`/store/p/${pr.id}${price ? `?cycle=${price.cycle}` : ""}`}>{str(p.cta_label) || t("site.order_now")}</Link></Button>
                </CardContent>
              </Card>
            );
          })}
        </div>
      )}
    </Section>
  );
}

function mark(v: string): React.ReactNode {
  return (v === "✓" || /^(yes|da|ja|oui|si|true)$/i.test(v) ? <CheckIcon className="mx-auto size-4 text-primary" aria-label={v} /> : v === "—" || v === "-" || /^(no|nu|nein|non|false)$/i.test(v) ? <span className="text-muted-foreground">—</span> : v);
}

/** Feature matrix: one column per plan, values comma-separated per row. */
function Comparison({ p }: { p: Record<string, unknown> }) {
  const { t } = useI18n();
  const plans = cells(p.plans).filter(Boolean);
  const rows = arr<Record<string, unknown>>(p.rows);
  const hot = Number(p.highlight ?? -1);
  const prices = cells(p.prices);
  const links = cells(p.links);
  if (!plans.length) return null;
  const col = (j: number) => (j === hot ? "bg-primary/10" : undefined);
  return (
    <Section>
      <Heading title={str(p.title)} subtitle={str(p.subtitle)} />
      <div className="overflow-x-auto rounded-lg border">
        <table className="w-full text-sm" data-testid="comparison">
          <thead className="bg-muted/50">
            <tr>
              <th className="p-3 text-left font-medium"><span className="sr-only">{str(p.title)}</span></th>
              {plans.map((pl, j) => (
                <th key={pl} className={cn("p-3 text-center align-bottom font-semibold", col(j))}>
                  {j === hot && <Badge className="mb-1">{str(p.badge) || t("site.popular")}</Badge>}
                  <span className="store-heading block">{pl}</span>
                  {prices[j] && <span className="block text-lg font-black text-primary tabular-nums">{prices[j]}</span>}
                </th>
              ))}
            </tr>
          </thead>
          <tbody>
            {rows.map((r, i) => {
              const vals = cells(r.values);
              return <tr key={i} className="border-t"><td className="p-3 font-medium">{str(r.feature)}</td>{plans.map((pl, j) => <td key={pl} className={cn("p-3 text-center tabular-nums", col(j))}>{mark(vals[j] ?? "")}</td>)}</tr>;
            })}
            {links.some((l) => safeHref(l)) && (
              <tr className="border-t"><td><span className="sr-only">{str(p.cta_label) || t("site.order_now")}</span></td>{plans.map((pl, j) => <td key={pl} className={cn("p-3 text-center", col(j))}>{safeHref(links[j]) && <SmartLink href={links[j]} size="default" variant={j === hot ? "default" : "outline"}>{str(p.cta_label) || t("site.order_now")}</SmartLink>}</td>)}</tr>
            )}
          </tbody>
        </table>
      </div>
    </Section>
  );
}

function initials(name: string) {
  return name.split(/\s+/).map((w) => w[0] ?? "").join("").slice(0, 2).toUpperCase() || "?";
}

function Avatar({ src, name, className }: { src: unknown; name: string; className?: string }) {
  const h = safeHref(src);
  return h
    ? <img src={h} alt="" className={cn("rounded-full border object-cover", className)} />
    : <span aria-hidden className={cn("flex items-center justify-center rounded-full border bg-primary/15 font-bold text-primary", className)}>{initials(name)}</span>;
}

/** Player reviews / quotes with optional 1-5 stars. */
function Testimonials({ p }: { p: Record<string, unknown> }) {
  const items = arr<Record<string, unknown>>(p.items);
  if (!items.length) return null;
  return (
    <Section>
      <Heading title={str(p.title)} subtitle={str(p.subtitle)} />
      <ul className="grid gap-4 md:grid-cols-3" data-testid="testimonials">
        {items.map((it, i) => {
          const stars = Math.max(0, Math.min(5, Math.round(Number(it.rating ?? 0))));
          return (
            <li key={i} className="store-card relative flex flex-col gap-3 rounded-xl border bg-card p-5 text-card-foreground shadow-xs">
              <QuotesIcon aria-hidden weight="fill" className="absolute right-4 top-4 size-8 text-primary/20" />
              {stars > 0 && <p className="flex gap-0.5 text-primary" aria-label={`${stars}/5`}>{Array.from({ length: 5 }, (_, j) => <StarIcon key={j} aria-hidden weight={j < stars ? "fill" : "regular"} className="size-4" />)}</p>}
              <blockquote className="text-sm text-pretty">{str(it.text)}</blockquote>
              <div className="mt-auto flex items-center gap-3 pt-2">
                <Avatar src={it.avatar} name={str(it.name)} className="size-9 text-xs" />
                <div><p className="text-sm font-semibold">{str(it.name)}</p>{str(it.role) && <p className="text-xs text-muted-foreground">{str(it.role)}</p>}</div>
              </div>
            </li>
          );
        })}
      </ul>
    </Section>
  );
}

/** Staff / team cards. */
function Staff({ p }: { p: Record<string, unknown> }) {
  const members = arr<Record<string, unknown>>(p.members);
  if (!members.length) return null;
  return (
    <Section>
      <Heading title={str(p.title)} subtitle={str(p.subtitle)} />
      <ul className="grid grid-cols-2 gap-4 md:grid-cols-3 lg:grid-cols-4" data-testid="staff">
        {members.map((m, i) => (
          <li key={i} className="store-card flex flex-col items-center gap-2 rounded-xl border bg-card p-5 text-center text-card-foreground shadow-xs">
            <Avatar src={m.avatar} name={str(m.name)} className="size-20 text-xl" />
            <p className="store-heading font-bold">{str(m.name)}</p>
            {str(m.role) && <Badge variant="secondary">{str(m.role)}</Badge>}
            {str(m.text) && <p className="text-xs text-muted-foreground">{str(m.text)}</p>}
          </li>
        ))}
      </ul>
    </Section>
  );
}

/** Numbered "how it works" steps. */
function Steps({ p }: { p: Record<string, unknown> }) {
  const items = arr<Record<string, unknown>>(p.items);
  if (!items.length) return null;
  return (
    <Section>
      <Heading title={str(p.title)} subtitle={str(p.subtitle)} />
      <ol className={cn("grid gap-4 sm:grid-cols-2", items.length >= 3 && "lg:grid-cols-3", items.length >= 4 && "xl:grid-cols-4")} data-testid="steps">
        {items.map((it, i) => {
          const I = BLOCK_ICONS[str(it.icon)];
          return (
            <li key={i} className="store-card relative flex flex-col gap-2 overflow-hidden rounded-xl border bg-card p-5 text-card-foreground shadow-xs">
              <span aria-hidden className="absolute -right-2 -top-4 text-7xl font-black text-primary/10 tabular-nums">{i + 1}</span>
              <span className="flex size-10 items-center justify-center rounded-lg bg-primary text-primary-foreground">{I ? <I aria-hidden className="size-5" /> : <b>{i + 1}</b>}</span>
              <p className="font-semibold">{str(it.title)}</p>
              {str(it.text) && <p className="text-sm text-muted-foreground">{str(it.text)}</p>}
            </li>
          );
        })}
      </ol>
    </Section>
  );
}

/** Event / launch countdown; hidden once it is over. */
function CountdownBlock({ p }: { p: Record<string, unknown> }) {
  const left = useSecondsLeft(str(p.ends_at));
  if (left <= 0) return null;
  return (
    <Section>
      <div className="store-sale relative flex flex-col items-center gap-4 overflow-hidden rounded-2xl border border-primary/40 bg-card p-8 text-center" data-testid="countdown-block">
        {str(p.title) && <h2 className="store-heading relative text-2xl font-bold md:text-3xl">{str(p.title)}</h2>}
        {str(p.text) && <p className="relative max-w-xl text-muted-foreground">{str(p.text)}</p>}
        <Countdown endsAt={str(p.ends_at)} className="relative" />
        {str(p.label) && <span className="relative"><SmartLink href={p.href}>{str(p.label)}</SmartLink></span>}
      </div>
    </Section>
  );
}

const RENDER: Record<Block["type"], (x: { p: Record<string, unknown> }) => React.ReactNode> = {
  hero: Hero, features: Features, pricing: Pricing, faq: Faq, cta: Cta, text: Text, image: ImageBlock, stats: Stats, products: Products, comparison: Comparison,
  testimonials: Testimonials, staff: Staff, steps: Steps, countdown: CountdownBlock,
};

/** Native renderer for declarative page blocks; unknown types are skipped. */
export function Blocks({ blocks }: { blocks: Block[] }) {
  return (
    <>
      {blocks.map((b, i) => {
        const R = RENDER[b.type];
        return R ? <R key={b.id ?? i} p={b.props ?? {}} /> : null;
      })}
    </>
  );
}
