import type { ReactNode } from "react";
import { UpdateBanner } from "@/components/admin/UpdateCheck";
import { PremiumWarningBanner } from "@/pages/admin/premium/Premium";
import { SetupWizardBanner } from "@/pages/admin/settings/GettingStarted";
import { useQuery } from "@tanstack/react-query";
import { Link } from "react-router";
import { auditLabel } from "@/lib/admin/audit";
import { WarningIcon, MoneyIcon, FileTextIcon, ListChecksIcon, HardDrivesIcon, ShoppingCartIcon, ClockCounterClockwiseIcon, CaretRightIcon, UsersIcon, ReceiptIcon, LifebuoyIcon, GlobeIcon } from "@phosphor-icons/react";
import { Card, CardAction, CardContent, CardDescription, CardHeader, CardTitle } from "@/components/ui/card";
import { Button } from "@/components/ui/button";
import { UserAvatar } from "@/components/account/UserAvatar";
import { EmptyState } from "@/components/EmptyState";
import { StatusBadge } from "@/components/StatusBadge";
import { WelcomeHero } from "@/components/admin/WelcomeHero";
import { useMe } from "@/lib/auth";
import type { Paged } from "@/lib/api";
import { Stat, type CurrencyTotal } from "@/components/Stat";
import { RevenueChart, type MonthRevenue } from "@/components/billing/RevenueChart";
import { PluginWidgets } from "@/components/PluginWidgets";
import { PluginSlot } from "@/components/plugin-ui/PluginSlot";
import { Replaceable } from "@/components/plugin-ui/AddonSlots";
import { api } from "@/lib/api";
import { formatMoney } from "@/lib/billing/billing";
import { formatNumber, formatDate, formatDateTime } from "@/lib/format";
import { useI18n } from "@/lib/i18n";
import { CustomizeDashboard, QuickLinksCard, StaffOnlineCard, StickyNotesCard, TodosCard, UpcomingCard, usePrefs } from "@/pages/admin/ops/AdminOps";
import { HealthWidget } from "@/pages/admin/ops/AdminTools";
import { NotificationCenterWidget } from "@/pages/admin/ops/NotificationCenter";
import type { Widget } from "@/lib/admin/adminOps";

interface DashOrder { id: string; number: number; status: string; currency: string; total: string }
interface DashInvoice { id: string; number: string | null; currency: string; total: string; amount_paid: string; due_at: string }
interface DashTicket { id: string; number: number; subject: string; status: string }
interface DashDomain { id: string; name: string; expires_on: string; customer_id: string }
interface AdminDashboard {
  revenue_month: CurrencyTotal[]; unpaid: CurrencyTotal[]; overdue: CurrencyTotal[];
  active_services: number; pending_orders: number; failed_jobs: number;
  orders_today: number; open_tickets: number; expiring_domains: number;
  orders_today_items: DashOrder[]; overdue_invoice_items: DashInvoice[];
  open_ticket_items: DashTicket[]; expiring_domain_items: DashDomain[];
  revenue_series: MonthRevenue[];
}

interface AuditEntry { id: number; actor_id: string | null; actor_email: string | null; actor_name: string | null; actor_avatar_version: number | null; action: string; created_at: string }

function RecentActivity() {
  const { t, tCode, lang } = useI18n();
  const { data } = useQuery({ queryKey: ["admin", "audit", "recent"], queryFn: () => api<Paged<AuditEntry>>("/admin/audit-logs?per_page=6"), retry: false });
  return (
    <Card className="h-full shadow-sm">
      <CardHeader>
        <CardTitle>{t("admin.dashboard.recent_activity")}</CardTitle>
        <CardDescription>{t("admin.dashboard.recent_activity_hint")}</CardDescription>
        <CardAction><Button asChild variant="ghost" size="sm"><Link to="/admin/audit">{t("common.view_all")}<CaretRightIcon aria-hidden /></Link></Button></CardAction>
      </CardHeader>
      <CardContent>
        {data && data.items.length === 0 ? <EmptyState icon={ClockCounterClockwiseIcon} title={t("common.no_data")} /> : (
          <ul className="flex flex-col gap-4">
            {(data?.items ?? []).map((e) => (
              <li key={e.id} className="flex items-start gap-3">
                <UserAvatar size="sm" className="mt-0.5 size-8" userId={e.actor_id} version={e.actor_avatar_version} name={e.actor_name ?? (e.actor_id ? null : t("admin.audit.system"))} email={e.actor_email} />
                <div className="min-w-0 flex-1">
                  <p className="truncate text-sm"><span className="font-medium">{e.actor_name || e.actor_email || t("admin.audit.system")}</span></p>
                  <p className="truncate text-xs text-muted-foreground">{auditLabel(tCode, e.action)}</p>
                </div>
                <time className="shrink-0 text-xs text-muted-foreground">{formatDateTime(e.created_at, lang)}</time>
              </li>
            ))}
          </ul>
        )}
      </CardContent>
    </Card>
  );
}

const currencyTotalCount = (l: CurrencyTotal[] | undefined) => (l ?? []).reduce((n, c) => n + c.count, 0);
const row = "flex min-h-11 items-center justify-between gap-3 py-2 text-sm";

function HomeListCard({ title, to, empty, children }: { title: string; to: string; empty: boolean; children: ReactNode }) {
  const { t } = useI18n();
  return (
    <Card className="h-full shadow-sm">
      <CardHeader>
        <CardTitle>{title}</CardTitle>
        <CardAction><Button asChild variant="ghost" size="sm"><Link to={to}>{t("common.view_all")}<CaretRightIcon aria-hidden /></Link></Button></CardAction>
      </CardHeader>
      <CardContent>{empty ? <p className="text-sm text-muted-foreground">{t("common.empty")}</p> : <ul className="flex flex-col divide-y">{children}</ul>}</CardContent>
    </Card>
  );
}

export function AdminDashboardPage() {
  const { data: me } = useMe();
  const { t, lang } = useI18n();
  const prefs = usePrefs();
  const { data } = useQuery({ queryKey: ["admin", "dashboard"], queryFn: () => api<AdminDashboard>("/admin/dashboard") });
  const money = (l: CurrencyTotal[] | undefined) => !l ? "…" : l.length === 0 ? "0" : l.map((c) => formatMoney(c.amount, c.currency, lang)).join(" · ");
  const n = (v: number | undefined) => (v === undefined ? "…" : formatNumber(v, lang));
  return (
    <div className="flex flex-col gap-6">
      <UpdateBanner />
      <PremiumWarningBanner />
      <WelcomeHero title={t("dashboard.welcome", { name: me?.display_name || me?.email || "" })} subtitle={t("admin.dashboard.hero_subtitle")}>
        <Button asChild><Link to="/admin/invoices"><ReceiptIcon aria-hidden />{t("nav.invoices")}</Link></Button>
        <Button asChild variant="outline"><Link to="/admin/customers"><UsersIcon aria-hidden />{t("nav.customers")}</Link></Button>
        {prefs.data && <CustomizeDashboard prefs={prefs.data} />}
      </WelcomeHero>
      <SetupWizardBanner />
      <PluginWidgets slot="admin.dashboard" />
      <PluginSlot slot="admin.dashboard" />
      {(prefs.data?.widgets ?? []).map((w: Widget) => {
        switch (w) {
          case "stats": return (
            <Replaceable key={w} section="stats"><div className="grid gap-3 *:min-w-0 sm:grid-cols-2 sm:gap-4 lg:grid-cols-3">
        <Stat icon={MoneyIcon} label={t("admin.dashboard.revenue_month")} value={money(data?.revenue_month)} tone="success" sub={data && t("admin.dashboard.payments", { count: currencyTotalCount(data.revenue_month) })} />
        <Stat icon={FileTextIcon} label={t("admin.dashboard.unpaid")} value={n(data && currencyTotalCount(data.unpaid))} sub={data?.unpaid.length ? money(data.unpaid) : undefined} to="/admin/invoices" tone={data && currencyTotalCount(data.unpaid) ? "warning" : "primary"} />
        <Stat icon={WarningIcon} label={t("admin.dashboard.overdue")} value={n(data && currencyTotalCount(data.overdue))} sub={data?.overdue.length ? money(data.overdue) : undefined} to="/admin/invoices" tone={data && currencyTotalCount(data.overdue) ? "danger" : "primary"} />
        <Stat icon={HardDrivesIcon} label={t("admin.dashboard.active_services")} value={n(data?.active_services)} to="/admin/services" />
        <Stat icon={ShoppingCartIcon} label={t("admin.dashboard.pending_orders")} value={n(data?.pending_orders)} to="/admin/orders" tone={data?.pending_orders ? "warning" : "primary"} />
        <Stat icon={ShoppingCartIcon} label={t("admin.dashboard.orders_today")} value={n(data?.orders_today)} to="/admin/orders" tone={data?.orders_today ? "warning" : "primary"} />
        <Stat icon={LifebuoyIcon} label={t("admin.dashboard.open_tickets")} value={n(data?.open_tickets)} to="/admin/tickets" tone={data?.open_tickets ? "warning" : "primary"} />
        <Stat icon={GlobeIcon} label={t("admin.dashboard.expiring_domains")} value={n(data?.expiring_domains)} to="/admin/domains" tone={data?.expiring_domains ? "warning" : "primary"} />
        <Stat icon={ListChecksIcon} label={t("admin.dashboard.failed_jobs")} value={n(data?.failed_jobs)} to="/admin/jobs" tone={data?.failed_jobs ? "danger" : "primary"} />
      </div></Replaceable>
          );
          case "revenue": return <Replaceable key={w} section="revenue"><RevenueChart series={data?.revenue_series ?? []} /></Replaceable>;
          case "activity": return <Replaceable key={w} section="activity"><RecentActivity /></Replaceable>;
          default: return null;
        }
      })}
      <div className="grid gap-4 *:min-w-0 md:grid-cols-2 xl:grid-cols-3">
        {(prefs.data?.widgets ?? []).map((w: Widget) => {
          switch (w) {
            case "orders_today": return (
              <HomeListCard key={w} title={t("ops.widget.orders_today")} to="/admin/orders" empty={!data || data.orders_today_items.length === 0}>
                {(data?.orders_today_items ?? []).map((o) => (
                  <li key={o.id}><Link to={`/admin/orders/${o.id}`} className={`${row} hover:bg-accent/50`}>
                    <span className="min-w-0 truncate">#{o.number}</span>
                    <span className="flex shrink-0 items-center gap-2 text-xs text-muted-foreground tabular-nums">{formatMoney(o.total, o.currency, lang)}<StatusBadge status={o.status} /></span>
                  </Link></li>
                ))}
              </HomeListCard>
            );
            case "overdue_invoices": return (
              <HomeListCard key={w} title={t("ops.widget.overdue_invoices")} to="/admin/invoices" empty={!data || data.overdue_invoice_items.length === 0}>
                {(data?.overdue_invoice_items ?? []).map((i) => (
                  <li key={i.id}><Link to={`/admin/invoices/${i.id}`} className={`${row} hover:bg-accent/50`}>
                    <span className="min-w-0 truncate">{i.number ?? t("billing.draft_invoice")}</span>
                    <span className="flex shrink-0 items-center gap-2 text-xs text-muted-foreground"><span className="tabular-nums">{formatMoney((Number(i.total) - Number(i.amount_paid)).toFixed(2), i.currency, lang)}</span><span>{formatDate(i.due_at, lang)}</span></span>
                  </Link></li>
                ))}
              </HomeListCard>
            );
            case "open_tickets": return (
              <HomeListCard key={w} title={t("ops.widget.open_tickets")} to="/admin/tickets" empty={!data || data.open_ticket_items.length === 0}>
                {(data?.open_ticket_items ?? []).map((k) => (
                  <li key={k.id}><Link to={`/admin/tickets/${k.id}`} className={`${row} hover:bg-accent/50`}>
                    <span className="min-w-0 truncate">#{k.number} {k.subject}</span><StatusBadge status={k.status} />
                  </Link></li>
                ))}
              </HomeListCard>
            );
            case "expiring_domains": return (
              <HomeListCard key={w} title={t("ops.widget.expiring_domains")} to="/admin/domains" empty={!data || data.expiring_domain_items.length === 0}>
                {(data?.expiring_domain_items ?? []).map((d) => (
                  <li key={d.id}><Link to={`/admin/domains/${d.id}`} className={`${row} hover:bg-accent/50`}>
                    <span className="min-w-0 truncate">{d.name}</span><span className="shrink-0 text-xs text-muted-foreground">{formatDate(d.expires_on, lang)}</span>
                  </Link></li>
                ))}
              </HomeListCard>
            );
            case "staff_online": return <StaffOnlineCard key={w} />;
            case "quick_links": return <QuickLinksCard key={w} links={prefs.data?.quick_links ?? []} />;
            case "notes": return <StickyNotesCard key={w} />;
            case "todos": return <TodosCard key={w} />;
            case "calendar": return <UpcomingCard key={w} />;
            case "health": return <HealthWidget key={w} />;
            case "notifications": return <NotificationCenterWidget key={w} />;
            default: return null;
          }
        })}
      </div>
    </div>
  );
}
import { widgetGridClass, type Widget } from "@/lib/admin/adminOps";
import { CustomizeDashboard, QuickLinksCard, StaffOnlineCard, TodosCard, UpcomingCard, usePrefs } from "@/pages/admin/ops/AdminOps";
function HomeListCard({ title, hint, to, empty, children }: { title: string; hint?: string; to: string; empty: boolean; children: ReactNode }) {
        {hint ? <CardDescription>{hint}</CardDescription> : null}
  const kpi = (count: number | undefined) => (count === undefined ? undefined : t("admin.dashboard.widget_total", { count }));
  const renderWidget = (w: Widget) => {
    const wrap = (node: ReactNode) => <div key={w} className={widgetGridClass(w)}>{node}</div>;
    switch (w) {
      case "stats":
        return wrap(
          <Replaceable section="stats"><div className="grid gap-3 *:min-w-0 sm:grid-cols-2 sm:gap-4 lg:grid-cols-3">
            <Stat icon={MoneyIcon} label={t("admin.dashboard.revenue_month")} value={money(data?.revenue_month)} tone="success" sub={data && t("admin.dashboard.payments", { count: currencyTotalCount(data.revenue_month) })} />
            <Stat icon={FileTextIcon} label={t("admin.dashboard.unpaid")} value={n(data && currencyTotalCount(data.unpaid))} sub={data?.unpaid.length ? money(data.unpaid) : undefined} to="/admin/invoices" tone={data && currencyTotalCount(data.unpaid) ? "warning" : "primary"} />
            <Stat icon={WarningIcon} label={t("admin.dashboard.overdue")} value={n(data && currencyTotalCount(data.overdue))} sub={data?.overdue.length ? money(data.overdue) : undefined} to="/admin/invoices" tone={data && currencyTotalCount(data.overdue) ? "danger" : "primary"} />
            <Stat icon={HardDrivesIcon} label={t("admin.dashboard.active_services")} value={n(data?.active_services)} to="/admin/services" />
            <Stat icon={ShoppingCartIcon} label={t("admin.dashboard.pending_orders")} value={n(data?.pending_orders)} to="/admin/orders" tone={data?.pending_orders ? "warning" : "primary"} />
            <Stat icon={ShoppingCartIcon} label={t("admin.dashboard.orders_today")} value={n(data?.orders_today)} to="/admin/orders" tone={data?.orders_today ? "warning" : "primary"} />
            <Stat icon={LifebuoyIcon} label={t("admin.dashboard.open_tickets")} value={n(data?.open_tickets)} to="/admin/tickets" tone={data?.open_tickets ? "warning" : "primary"} />
            <Stat icon={GlobeIcon} label={t("admin.dashboard.expiring_domains")} value={n(data?.expiring_domains)} to="/admin/domains" tone={data?.expiring_domains ? "warning" : "primary"} />
            <Stat icon={ListChecksIcon} label={t("admin.dashboard.failed_jobs")} value={n(data?.failed_jobs)} to="/admin/jobs" tone={data?.failed_jobs ? "danger" : "primary"} />
          </div></Replaceable>,
        );
      case "revenue":
        return wrap(<Replaceable section="revenue"><RevenueChart series={data?.revenue_series ?? []} /></Replaceable>);
      case "activity":
        return wrap(<Replaceable section="activity"><RecentActivity /></Replaceable>);
      case "orders_today":
        return wrap(
          <HomeListCard title={t("ops.widget.orders_today")} hint={kpi(data?.orders_today)} to="/admin/orders" empty={!data || data.orders_today_items.length === 0}>
            {(data?.orders_today_items ?? []).map((o) => (
              <li key={o.id}><Link to={`/admin/orders/${o.id}`} className={`${row} hover:bg-accent/50`}>
                <span className="min-w-0 truncate">#{o.number}</span>
                <span className="flex shrink-0 items-center gap-2 text-xs text-muted-foreground tabular-nums">{formatMoney(o.total, o.currency, lang)}<StatusBadge status={o.status} /></span>
              </Link></li>
          </HomeListCard>,
        );
      case "overdue_invoices":
        return wrap(
          <HomeListCard title={t("ops.widget.overdue_invoices")} hint={kpi(data && currencyTotalCount(data.overdue))} to="/admin/invoices" empty={!data || data.overdue_invoice_items.length === 0}>
            {(data?.overdue_invoice_items ?? []).map((i) => (
              <li key={i.id}><Link to={`/admin/invoices/${i.id}`} className={`${row} hover:bg-accent/50`}>
                <span className="min-w-0 truncate">{i.number ?? t("billing.draft_invoice")}</span>
                <span className="flex shrink-0 items-center gap-2 text-xs text-muted-foreground"><span className="tabular-nums">{formatMoney((Number(i.total) - Number(i.amount_paid)).toFixed(2), i.currency, lang)}</span><span>{formatDate(i.due_at, lang)}</span></span>
              </Link></li>
          </HomeListCard>,
        );
      case "open_tickets":
        return wrap(
          <HomeListCard title={t("ops.widget.open_tickets")} hint={kpi(data?.open_tickets)} to="/admin/tickets" empty={!data || data.open_ticket_items.length === 0}>
            {(data?.open_ticket_items ?? []).map((k) => (
              <li key={k.id}><Link to={`/admin/tickets/${k.id}`} className={`${row} hover:bg-accent/50`}>
                <span className="min-w-0 truncate">#{k.number} {k.subject}</span><StatusBadge status={k.status} />
              </Link></li>
          </HomeListCard>,
        );
      case "expiring_domains":
        return wrap(
          <HomeListCard title={t("ops.widget.expiring_domains")} hint={kpi(data?.expiring_domains)} to="/admin/domains" empty={!data || data.expiring_domain_items.length === 0}>
            {(data?.expiring_domain_items ?? []).map((d) => (
              <li key={d.id}><Link to={`/admin/domains/${d.id}`} className={`${row} hover:bg-accent/50`}>
                <span className="min-w-0 truncate">{d.name}</span><span className="shrink-0 text-xs text-muted-foreground">{formatDate(d.expires_on, lang)}</span>
              </Link></li>
          </HomeListCard>,
        );
      case "staff_online":
        return wrap(<StaffOnlineCard />);
      case "quick_links":
        return wrap(<QuickLinksCard links={prefs.data?.quick_links ?? []} />);
      case "todos":
        return wrap(<TodosCard />);
      case "calendar":
        return wrap(<UpcomingCard />);
      case "health":
        return wrap(<HealthWidget />);
      default:
        return null;
    }
  };
        {(prefs.data?.widgets ?? []).map(renderWidget)}
