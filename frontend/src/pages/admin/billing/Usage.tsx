import { useState } from "react";
import { Link } from "react-router";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { ArrowsClockwiseIcon, ChartBarIcon, PencilSimpleIcon, PlusIcon, ReceiptIcon, TrashIcon } from "@phosphor-icons/react";
import { ConfirmAction } from "@/components/ConfirmAction";
import { FormError } from "@/components/Field";
import { ListPage } from "@/components/ListPage";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle, DialogTrigger } from "@/components/ui/dialog";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import { Switch } from "@/components/ui/switch";
import { api, ApiError } from "@/lib/api";
import { formatDate, formatMoney, type Product, type Service } from "@/lib/billing/billing";
import { newUuid } from "@/lib/ids";
import { useI18n } from "@/lib/i18n";
import {
  draftFromMetric, metricPayload, periodEstimate, periodVariant, sampleSummary, showUsageDialog, trimDecimal, usageInvoiceHref, validQuantity,
  type MetricDraft, type SampleResult, type UsageHistoryResponse, type UsageMetric, type UsagePeriod,
} from "@/lib/billing/usage";

const EMPTY: MetricDraft = { product_id: "", key: "", name: "", unit: "", unit_price: "", included_quantity: "0", active: true, source_key: "", source_divisor: "1", aggregate: "sum" };
const ALL_PRODUCTS = "__all__";

function useErr() {
  const { t, tCode } = useI18n();
  const [error, setError] = useState<string | null>(null);
  return { error, setError, fail: (e: unknown) => setError(e instanceof ApiError ? tCode(e.code) : t("error.internal")) };
}

function MetricDialog({ products, metric }: { products: Product[]; metric?: UsageMetric }) {
  const { t } = useI18n();
  const qc = useQueryClient();
  const [open, setOpen] = useState(false);
  const [d, setD] = useState<MetricDraft>(metric ? draftFromMetric(metric) : EMPTY);
  const e = useErr();
  const body = metricPayload(d);
  const save = useMutation({
    mutationFn: () => api(metric ? `/admin/usage-metrics/${metric.id}` : "/admin/usage-metrics", { method: metric ? "PUT" : "POST", body }),
    onSuccess: () => { setOpen(false); e.setError(null); if (!metric) setD(EMPTY); void qc.invalidateQueries({ queryKey: ["admin", "usage-metrics"] }); },
    onError: e.fail,
  });
  const f = (k: keyof MetricDraft, label: string, extra: object = {}) => (
    <div className="grid gap-2"><Label htmlFor={`m-${k}`}>{label}</Label><Input id={`m-${k}`} value={String(d[k])} onChange={(ev) => setD({ ...d, [k]: ev.target.value })} {...extra} /></div>
  );
  return (
    <Dialog open={open} onOpenChange={(v) => { setOpen(v); if (v && metric) setD(draftFromMetric(metric)); if (v && !metric) setD(EMPTY); }}>
      <DialogTrigger asChild>{metric ? <Button size="icon" variant="ghost" aria-label={t("common.edit")}><PencilSimpleIcon aria-hidden /></Button> : <Button size="sm"><PlusIcon aria-hidden />{t("usage.new_metric")}</Button>}</DialogTrigger>
      <DialogContent className="max-h-[90dvh] overflow-y-auto sm:max-w-lg">
        <DialogHeader><DialogTitle>{metric ? metric.name : t("usage.new_metric")}</DialogTitle><DialogDescription>{metric ? t("usage.key_locked") : t("usage.metric_help")}</DialogDescription></DialogHeader>
        <FormError message={e.error} />
        <div className="grid gap-3">
          <div className="grid gap-2">
            <Label htmlFor="m-product">{t("billing.product")}</Label>
            <Select value={d.product_id || undefined} onValueChange={(v) => setD({ ...d, product_id: v })} disabled={!!metric}>
              <SelectTrigger id="m-product" className="w-full"><SelectValue placeholder={t("billing.product")} /></SelectTrigger>
              <SelectContent>{products.map((p) => <SelectItem key={p.id} value={p.id}>{p.name}</SelectItem>)}</SelectContent>
            </Select>
          </div>
          <div className="grid gap-3 *:min-w-0 sm:grid-cols-2">
            {f("key", t("usage.key"), { className: "font-mono", placeholder: "bandwidth_gb", disabled: !!metric, readOnly: !!metric })}
            {f("name", t("usage.name"))}
            {f("unit", t("usage.unit"), { placeholder: "GB" })}
            {f("unit_price", t("usage.unit_price"), { inputMode: "decimal" })}
            {f("included_quantity", t("usage.included"), { inputMode: "decimal" })}
            {f("source_key", t("usage.source_key"), { className: "font-mono", placeholder: "disk_mb" })}
            {f("source_divisor", t("usage.source_divisor"), { inputMode: "decimal" })}
            <div className="grid gap-2">
              <Label htmlFor="m-agg">{t("usage.aggregate")}</Label>
              <Select value={d.aggregate} onValueChange={(v) => setD({ ...d, aggregate: v as "sum" | "max" })}>
                <SelectTrigger id="m-agg" className="w-full"><SelectValue /></SelectTrigger>
                <SelectContent><SelectItem value="sum">{t("usage.aggregate_sum")}</SelectItem><SelectItem value="max">{t("usage.aggregate_max")}</SelectItem></SelectContent>
              </Select>
            </div>
            <p className="text-xs text-muted-foreground sm:col-span-2">{t("usage.source_help")}</p>
            <div className="flex items-center gap-2 self-end pb-2"><Switch id="m-active" checked={d.active} onCheckedChange={(v) => setD({ ...d, active: v })} /><Label htmlFor="m-active">{t("usage.active")}</Label></div>
          </div>
        </div>
        <DialogFooter><Button disabled={!body || save.isPending} onClick={() => save.mutate()}>{t("common.save")}</Button></DialogFooter>
      </DialogContent>
    </Dialog>
  );
}

export function AdminUsageMetricsPage() {
  const { t } = useI18n();
  const qc = useQueryClient();
  const e = useErr();
  const [billed, setBilled] = useState<number | null>(null);
  const [productFilter, setProductFilter] = useState(ALL_PRODUCTS);
  const metricsUrl = productFilter === ALL_PRODUCTS ? "/admin/usage-metrics" : `/admin/usage-metrics?product_id=${encodeURIComponent(productFilter)}`;
  const { data, isLoading } = useQuery({ queryKey: ["admin", "usage-metrics", productFilter], queryFn: () => api<{ items: UsageMetric[] }>(metricsUrl) });
  const { data: prods } = useQuery({ queryKey: ["admin", "products", "all"], queryFn: () => api<{ items: Product[] }>("/admin/catalog/products") });
  const products = prods?.items ?? [];
  const name = (id: string) => products.find((p) => p.id === id)?.name ?? "-";
  const del = useMutation({ mutationFn: (id: string) => api(`/admin/usage-metrics/${id}`, { method: "DELETE" }), onSuccess: () => qc.invalidateQueries({ queryKey: ["admin", "usage-metrics"] }), onError: e.fail });
  const [sampled, setSampled] = useState<{ recorded: number; services: number; unavailable: number } | null>(null);
  const sample = useMutation({ mutationFn: () => api<SampleResult>("/admin/usage/sample", { method: "POST" }), onSuccess: (r) => setSampled(sampleSummary(r)), onError: e.fail });
  const bill = useMutation({ mutationFn: () => api<{ invoices: number }>("/admin/usage/bill", { method: "POST" }), onSuccess: (r) => setBilled(r.invoices), onError: e.fail });
  return (
    <ListPage<UsageMetric>
      title={t("usage.title")} description={t("usage.description")}
      actions={
        <div className="flex flex-wrap gap-2">
          <Select value={productFilter} onValueChange={setProductFilter}>
            <SelectTrigger className="w-[12rem]" aria-label={t("usage.filter_product")}><SelectValue placeholder={t("usage.filter_product")} /></SelectTrigger>
            <SelectContent>
              <SelectItem value={ALL_PRODUCTS}>{t("usage.all_products")}</SelectItem>
              {products.map((p) => <SelectItem key={p.id} value={p.id}>{p.name}</SelectItem>)}
            </SelectContent>
          </Select>
          <Button size="sm" variant="outline" disabled={sample.isPending} onClick={() => sample.mutate()}><ArrowsClockwiseIcon aria-hidden />{t("usage.sample_now")}</Button>
          <Button size="sm" variant="outline" disabled={bill.isPending} onClick={() => bill.mutate()}><ReceiptIcon aria-hidden />{t("usage.bill_now")}</Button>
          <MetricDialog products={products} />
        </div>
      }
      rows={data?.items} loading={isLoading} rowKey={(m) => m.id} emptyIcon={ChartBarIcon} emptyTitle={t("usage.no_metrics")}
      columns={[
        { header: t("usage.name"), cell: (m) => m.name, primary: true },
        { header: t("usage.key"), cell: (m) => <span className="font-mono text-xs">{m.key}</span> },
        { header: t("usage.source"), cell: (m) => m.source_key ? <span className="font-mono text-xs">{m.source_key}{m.source_divisor && trimDecimal(m.source_divisor) !== "1" ? ` ÷ ${trimDecimal(m.source_divisor)}` : ""} · {m.aggregate}</span> : <span className="text-muted-foreground">{t("usage.source_api")}</span> },
        { header: t("billing.product"), cell: (m) => name(m.product_id) },
        { header: t("usage.unit_price"), cell: (m) => `${trimDecimal(m.unit_price)} / ${m.unit}` },
        { header: t("usage.included"), cell: (m) => `${trimDecimal(m.included_quantity)} ${m.unit}` },
        { header: t("billing.status"), cell: (m) => <Badge variant={m.active ? "default" : "outline"}>{m.active ? t("usage.active") : t("usage.inactive")}</Badge> },
        { header: "", cell: (m) => (
          <div className="flex gap-1">
            <MetricDialog products={products} metric={m} />
            <ConfirmAction description={t("usage.delete_confirm")} onConfirm={() => del.mutate(m.id)}><Button size="icon" variant="ghost" aria-label={t("common.delete")}><TrashIcon aria-hidden /></Button></ConfirmAction>
          </div>
        ) },
      ]}
    >
      <FormError message={e.error} />
      {sampled !== null && <p className="text-sm text-muted-foreground">{t("usage.sampled_detail", { recorded: sampled.recorded, services: sampled.services, unavailable: sampled.unavailable })}</p>}
      {billed !== null && <p className="text-sm text-muted-foreground">{t("usage.billed_n", { n: billed })}</p>}
    </ListPage>
  );
}

/** Per-period usage breakdown, shared by admin and client. */
export function UsageHistory({ items, currency, admin }: { items: UsagePeriod[]; currency: string; admin?: boolean }) {
  const { t, tCode, lang } = useI18n();
  if (items.length === 0) return <p className="text-sm text-muted-foreground">{t("usage.no_usage")}</p>;
  return (
    <div className="flex flex-col gap-4">
      {items.map(({ period: p, metrics }) => {
        const est = periodEstimate(metrics);
        const total = p.total ?? est.toFixed(4);
        const invoiceHref = usageInvoiceHref(admin, p.invoice_id);
        return (
          <section key={p.id} className="flex flex-col gap-2 rounded-md border p-3">
            <div className="flex flex-wrap items-center justify-between gap-2 text-sm">
              <span className="font-medium">{formatDate(p.period_start, lang)} – {formatDate(p.period_end, lang)}</span>
              <span className="flex flex-wrap items-center gap-2">
                <Badge variant={periodVariant(p.status)}>{tCode(`usage.status.${p.status}`)}</Badge>
                {p.status === "open" && <span className="text-xs text-muted-foreground">{t("usage.open_estimate")}</span>}
                <span className="tabular-nums">{formatMoney(total, currency, lang)}</span>
                {invoiceHref && <Button asChild size="sm" variant="outline"><Link to={invoiceHref}>{t("usage.view_invoice")}</Link></Button>}
              </span>
            </div>
            {metrics.length === 0 ? <p className="text-xs text-muted-foreground">{t("usage.no_usage")}</p> : (
              <ul className="grid gap-1 text-sm">
                {metrics.map((m) => (
                  <li key={m.key} className="grid grid-cols-[1fr_auto] gap-x-3">
                    <span>{m.name}</span>
                    <span className="text-right tabular-nums">{formatMoney(m.charge, currency, lang)}</span>
                    <span className="col-span-2 text-xs text-muted-foreground">{t("usage.line", { used: trimDecimal(m.quantity), included: trimDecimal(m.included), billable: trimDecimal(m.billable), unit: m.unit, price: trimDecimal(m.unit_price) })}</span>
                  </li>
                ))}
              </ul>
            )}
          </section>
        );
      })}
    </div>
  );
}

/** Usage dialog for a service; admins can also record usage manually. */
export function ServiceUsageDialog({ service, admin }: { service: Service; admin?: boolean }) {
  const { t } = useI18n();
  const qc = useQueryClient();
  const [open, setOpen] = useState(false);
  const [metric, setMetric] = useState("");
  const [qty, setQty] = useState("");
  const e = useErr();
  const base = `/${admin ? "admin" : "client"}/services/${service.id}/usage`;
  const key = [admin ? "admin" : "client", "usage", service.id];
  const { data } = useQuery({ queryKey: key, queryFn: () => api<UsageHistoryResponse>(base), enabled: open });
  const { data: metrics } = useQuery({
    queryKey: ["admin", "usage-metrics", service.product_id],
    queryFn: () => api<{ items: UsageMetric[] }>(`/admin/usage-metrics?product_id=${encodeURIComponent(service.product_id)}`),
    enabled: open && !!admin,
  });
  const mine = (metrics?.items ?? []).filter((m) => m.active);
  const catalog = data?.catalog ?? [];
  const rec = useMutation({
    mutationFn: () => api(base, { method: "POST", body: { metric, quantity: qty.trim(), idempotency_key: newUuid() } }),
    onSuccess: () => { setQty(""); e.setError(null); void qc.invalidateQueries({ queryKey: key }); },
    onError: e.fail,
  });
  if (!showUsageDialog(admin, service.has_usage)) return null;
  return (
    <Dialog open={open} onOpenChange={setOpen}>
      <DialogTrigger asChild><Button size="sm" variant="ghost"><ChartBarIcon aria-hidden />{t("usage.usage")}</Button></DialogTrigger>
      <DialogContent className="max-h-[90dvh] overflow-y-auto sm:max-w-lg">
        <DialogHeader><DialogTitle>{t("usage.usage")} · {service.product_name}</DialogTitle><DialogDescription>{t("usage.billed_at_end")}</DialogDescription></DialogHeader>
        <FormError message={e.error} />
        {admin && mine.length > 0 && (
          <div className="grid gap-2 *:min-w-0 sm:grid-cols-[1fr_7rem_auto] sm:items-end">
            <div className="grid gap-2"><Label htmlFor="u-metric">{t("usage.metric")}</Label>
              <Select value={metric || undefined} onValueChange={setMetric}>
                <SelectTrigger id="u-metric" className="w-full"><SelectValue placeholder={t("usage.metric")} /></SelectTrigger>
                <SelectContent>{mine.map((m) => <SelectItem key={m.id} value={m.key}>{m.name} ({m.unit})</SelectItem>)}</SelectContent>
              </Select>
            </div>
            <div className="grid gap-2"><Label htmlFor="u-qty">{t("usage.quantity")}</Label><Input id="u-qty" inputMode="decimal" value={qty} onChange={(ev) => setQty(ev.target.value)} /></div>
            <Button disabled={!metric || !validQuantity(qty) || rec.isPending} onClick={() => rec.mutate()}><PlusIcon aria-hidden />{t("usage.record")}</Button>
          </div>
        )}
        {admin && mine.length === 0 && catalog.length === 0 && (data?.items.length ?? 0) === 0 && (
          <p className="text-sm text-muted-foreground">{t("usage.no_product_metrics")}</p>
        )}
        <UsageHistory items={data?.items ?? []} currency={service.currency} admin={admin} />
      </DialogContent>
    </Dialog>
  );
}
import { ServiceUsageCharts } from "@/components/billing/ServiceUsageCharts";
import { metricPayload, periodVariant, trimDecimal, validQuantity, type MetricDraft, type UsageMetric, type UsagePeriod } from "@/lib/billing/usage";
  const [d, setD] = useState<MetricDraft>(metric ? { ...metric, unit_price: trimDecimal(metric.unit_price), included_quantity: trimDecimal(metric.included_quantity), source_divisor: trimDecimal(metric.source_divisor ?? "1"), source_key: metric.source_key ?? "", aggregate: metric.aggregate ?? "sum" } : EMPTY);
        <DialogHeader><DialogTitle>{metric ? metric.name : t("usage.new_metric")}</DialogTitle><DialogDescription>{t("usage.metric_help")}</DialogDescription></DialogHeader>
            <Select value={d.product_id || undefined} onValueChange={(v) => setD({ ...d, product_id: v })}>
            {f("key", t("usage.key"), { className: "font-mono", placeholder: "bandwidth_gb" })}
  const { data, isLoading } = useQuery({ queryKey: ["admin", "usage-metrics"], queryFn: () => api<{ items: UsageMetric[] }>("/admin/usage-metrics") });
  const [sampled, setSampled] = useState<number | null>(null);
  const sample = useMutation({ mutationFn: () => api<{ recorded: number }>("/admin/usage/sample", { method: "POST" }), onSuccess: (r) => setSampled(r.recorded), onError: e.fail });
      {sampled !== null && <p className="text-sm text-muted-foreground">{t("usage.sampled_n", { n: sampled })}</p>}
export function UsageHistory({ items, currency }: { items: UsagePeriod[]; currency: string }) {
        const est = metrics.reduce((a, m) => a + Number(m.charge), 0);
              <span className="font-medium">{formatDate(p.period_start, lang)}, {formatDate(p.period_end, lang)}</span>
              <span className="flex items-center gap-2">
                <span className="tabular-nums">{formatMoney(p.total ?? est.toFixed(4), currency, lang)}</span>
  const { data } = useQuery({ queryKey: key, queryFn: () => api<{ items: UsagePeriod[] }>(base), enabled: open });
  const { data: metrics } = useQuery({ queryKey: ["admin", "usage-metrics"], queryFn: () => api<{ items: UsageMetric[] }>("/admin/usage-metrics"), enabled: open && !!admin });
  const mine = (metrics?.items ?? []).filter((m) => m.product_id === service.product_id && m.active);
      <DialogContent className="max-h-[90dvh] overflow-y-auto sm:max-w-2xl">
        <ServiceUsageCharts serviceId={service.id} admin={admin} enabled={open} compact />
        <UsageHistory items={data?.items ?? []} currency={service.currency} />
