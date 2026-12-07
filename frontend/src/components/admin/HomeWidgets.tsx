import type { ReactNode } from "react";
import { Link } from "react-router";
import { useQuery } from "@tanstack/react-query";
import { BookOpenTextIcon, CaretRightIcon, FileTextIcon, GlobeIcon, HardDrivesIcon, LifebuoyIcon, MegaphoneIcon, type Icon } from "@phosphor-icons/react";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Card, CardAction, CardContent, CardHeader, CardTitle } from "@/components/ui/card";
import { StatusBadge } from "@/components/StatusBadge";
import { PluginSlot } from "@/components/plugin-ui/PluginSlot";
import { api } from "@/lib/api";
import { usePublicSite } from "@/lib/admin/site";
import { formatDate, formatMoney } from "@/lib/billing/billing";
import { enabledHomeWidgets, type HomeWidgetId } from "@/lib/client/homeWidgets";
import { useI18n } from "@/lib/i18n";
import type { TranslationKey } from "@/lib/i18n-core";

export interface Home {
  owner: boolean;
  services: { id: string; product_name: string; status: string; currency: string; recurring_amount: string; next_due_date: string | null }[] | null;
  invoices: { id: string; number: string | null; currency: string; total: string; amount_paid: string; due_at: string | null; overdue: boolean }[] | null;
  tickets: { id: string; number: number; subject: string; status: string; priority?: string; last_reply_at?: string | null }[] | null;
  domains: { id: string; name: string; expires_on: string; auto_renew: boolean; days_left: number }[] | null;
  announcements: { id: string; title: string; excerpt: string; published_at: string }[];
  kb: { id: string; slug: string; title: string }[];
}

function Widget({ id, icon: I, title, to, empty, children }: { id: HomeWidgetId; icon: Icon; title: string; to: string; empty: boolean; children: ReactNode }) {
  const { t } = useI18n();
  return (
    <Card className="shadow-sm" data-home-widget={id}>
      <CardHeader>
        <CardTitle className="flex min-w-0 items-center gap-2"><I weight="duotone" className="size-5 text-primary" aria-hidden />{title}</CardTitle>
        <CardAction><Button asChild variant="ghost" size="sm"><Link to={to}>{t("common.view_all")}<CaretRightIcon aria-hidden /></Link></Button></CardAction>
      </CardHeader>
      <CardContent>{empty ? <p className="text-sm text-muted-foreground">{t("home.nothing")}</p> : <ul className="flex flex-col divide-y">{children}</ul>}</CardContent>
    </Card>
  );
}

const row = "flex min-h-11 items-center justify-between gap-3 py-2 text-sm";

/** Client home widgets, each shown only when the viewer may see that area, then plugin widgets. */
export function HomeWidgets() {
  const { t, tCode, lang } = useI18n();
  const site = usePublicSite();
  const enabled = enabledHomeWidgets(site.data?.config.client_dashboard_widgets);
  const { data } = useQuery({ queryKey: ["client", "home", lang], queryFn: () => api<Home>(`/client/home?locale=${lang}`) });
  if (!data) return null;

  const panel = (id: HomeWidgetId): ReactNode | null => {
    switch (id) {
      case "services":
        return data.services && (
          <Widget id="services" icon={HardDrivesIcon} title={t("home.active_services")} to="/services" empty={data.services.length === 0}>
            {data.services.map((s) => (
              <li key={s.id}>
                <Link to={`/services/${s.id}`} className={`${row} hover:bg-accent/50`}>
                  <span className="min-w-0">
                    <span className="block truncate font-medium">{s.product_name}</span>
                    {s.next_due_date && <span className="text-xs text-muted-foreground">{t("home.due", { date: formatDate(s.next_due_date, lang) })}</span>}
                  </span>
                  <span className="flex shrink-0 flex-col items-end gap-1">
                    <span className="tabular-nums text-xs text-muted-foreground">{formatMoney(s.recurring_amount, s.currency, lang)}</span>
                    <StatusBadge status={s.status} />
                  </span>
                </Link>
              </li>
            ))}
          </Widget>
        );
      case "invoices":
        return data.invoices && (
          <Widget id="invoices" icon={FileTextIcon} title={t("home.unpaid_invoices")} to="/invoices" empty={data.invoices.length === 0}>
            {data.invoices.map((i) => (
              <li key={i.id}>
                <Link to={`/invoices/${i.id}`} className={`${row} hover:bg-accent/50`}>
                  <span className="min-w-0">
                    <span className="font-medium">{i.number ?? t("billing.draft_invoice")}</span>
                    {i.overdue
                      ? <span className="ml-2 text-xs text-destructive">{t("home.overdue")}</span>
                      : i.due_at && <span className="mt-0.5 block text-xs text-muted-foreground">{t("home.due", { date: formatDate(i.due_at, lang) })}</span>}
                  </span>
                  <span className="tabular-nums font-medium">{formatMoney((Number(i.total) - Number(i.amount_paid)).toFixed(2), i.currency, lang)}</span>
                </Link>
              </li>
            ))}
          </Widget>
        );
      case "tickets":
        return data.tickets && (
          <Widget id="tickets" icon={LifebuoyIcon} title={t("home.open_tickets")} to="/tickets" empty={data.tickets.length === 0}>
            {data.tickets.map((k) => (
              <li key={k.id}>
                <Link to={`/tickets/${k.id}`} className={`${row} hover:bg-accent/50`}>
                  <span className="min-w-0">
                    <span className="block truncate font-medium">#{k.number} {k.subject}</span>
                    {k.last_reply_at && <span className="text-xs text-muted-foreground">{t("tickets.last_reply")}: {formatDate(k.last_reply_at, lang)}</span>}
                  </span>
                  <span className="flex shrink-0 flex-col items-end gap-1">
                    {k.priority && <Badge variant={k.priority === "urgent" || k.priority === "high" ? "destructive" : "secondary"}>{tCode(`tickets.priority.${k.priority}` as TranslationKey)}</Badge>}
                    <StatusBadge status={k.status} />
                  </span>
                </Link>
              </li>
            ))}
          </Widget>
        );
      case "domains":
        return data.domains && (
          <Widget id="domains" icon={GlobeIcon} title={t("home.domains_expiring")} to="/domains" empty={data.domains.length === 0}>
            {data.domains.map((d) => (
              <li key={d.id}>
                <Link to={`/domains/${d.id}`} className={`${row} hover:bg-accent/50`}>
                  <span className="min-w-0">
                    <span className="block truncate font-medium">{d.name}</span>
                    <span className="text-xs text-muted-foreground">{t("domains.expires")}: {formatDate(d.expires_on, lang)}</span>
                  </span>
                  <span className="flex shrink-0 flex-col items-end gap-1 text-xs">
                    <Badge variant={d.days_left <= 14 ? "destructive" : "secondary"}>{t("home.days_left", { n: d.days_left })}</Badge>
                    {d.auto_renew && <span className="text-muted-foreground">{t("home.auto_renew")}</span>}
                  </span>
                </Link>
              </li>
            ))}
          </Widget>
        );
      case "announcements":
        return (
          <Widget id="announcements" icon={MegaphoneIcon} title={t("nav.announcements")} to="/announcements" empty={data.announcements.length === 0}>
            {data.announcements.map((a) => <li key={a.id} className="grid gap-0.5 py-2 text-sm"><span className="font-medium">{a.title}</span><span className="line-clamp-2 text-xs text-muted-foreground">{a.excerpt}</span></li>)}
          </Widget>
        );
      case "kb":
        return (
          <Widget id="kb" icon={BookOpenTextIcon} title={t("home.kb_suggestions")} to="/kb" empty={data.kb.length === 0}>
            {data.kb.map((a) => <li key={a.id}><Link to={`/kb/${a.slug}`} className={`${row} hover:bg-accent/50`}>{a.title}<CaretRightIcon aria-hidden className="text-muted-foreground" /></Link></li>)}
          </Widget>
        );
      default:
        return null;
    }
  };

  return (
    <div className="flex flex-col gap-4">
      <div className="grid gap-4 *:min-w-0 md:grid-cols-2 xl:grid-cols-3" data-testid="home-widgets">
        {enabled.map((id) => {
          const node = panel(id);
          return node ? <div key={id}>{node}</div> : null;
        })}
      </div>
      <PluginSlot slot="client.home" />
    </div>
  );
}