import { useState } from "react";
import { ArrowsDownUpIcon, XCircleIcon } from "@phosphor-icons/react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Button } from "@/components/ui/button";
import { Badge } from "@/components/ui/badge";
import { Dialog, DialogContent, DialogDescription, DialogHeader, DialogTitle, DialogTrigger } from "@/components/ui/dialog";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import { FormError } from "@/components/Field";
import { ConfirmAction } from "@/components/ConfirmAction";
import { api, ApiError } from "@/lib/api";
import { formatDate, formatMoney, type Service } from "@/lib/billing/billing";
import { useI18n } from "@/lib/i18n";
import { cancelReasonLabel, OPEN_CHANGE, type Lifecycle } from "@/pages/client/services/ServiceManage";

/** Admin: move a customer's service to another plan (upgrade invoices, downgrade schedules). */
export function AdminPlanChangeDialog({ service }: { service: Service }) {
  const { t, tCode, lang } = useI18n();
  const qc = useQueryClient();
  const [open, setOpen] = useState(false);
  const [target, setTarget] = useState("");
  const [error, setError] = useState<string | null>(null);
  const base = `/admin/services/${service.id}`;
  const key = ["admin", "services", service.id, "lifecycle"];
  const { data } = useQuery({ queryKey: key, queryFn: () => api<Lifecycle>(`${base}/lifecycle`), enabled: open });
  const done = () => { setError(null); setTarget(""); void qc.invalidateQueries({ queryKey: ["admin"] }); };
  const fail = (e: unknown) => setError(e instanceof ApiError ? tCode(e.code) : t("error.internal"));
  const change = useMutation({ mutationFn: () => api(`${base}/change`, { method: "POST", body: { product_id: target } }), onSuccess: done, onError: fail });
  const undo = useMutation({ mutationFn: () => api(`${base}/change`, { method: "DELETE" }), onSuccess: done, onError: fail });
  const pending = data?.changes.find((c) => OPEN_CHANGE.includes(c.status));
  const opt = data?.options.find((o) => o.product_id === target);
  const money = (v: string) => formatMoney(v, service.currency, lang);
  if (["terminated", "cancelled", "fraud"].includes(service.status)) return null;
  return (
    <Dialog open={open} onOpenChange={setOpen}>
      <DialogTrigger asChild><Button size="sm" variant="ghost"><ArrowsDownUpIcon aria-hidden />{t("lifecycle.change_plan")}</Button></DialogTrigger>
      <DialogContent className="max-h-[90dvh] overflow-y-auto sm:max-w-lg">
        <DialogHeader>
          <DialogTitle>{service.product_name}</DialogTitle>
          <DialogDescription>{t("lifecycle.admin_hint")}</DialogDescription>
        </DialogHeader>
        <FormError message={error} />
        {pending ? (
          <div className="flex flex-col gap-2 text-sm">
            <p>
              <Badge variant="secondary">{tCode(`lifecycle.status.${pending.status}`)}</Badge>{" "}
              {pending.to_product_name}
              {pending.effective_date ? ` · ${t("lifecycle.effective")} ${formatDate(pending.effective_date, lang)}` : ""}
            </p>
            <div><Button size="sm" variant="outline" disabled={undo.isPending} onClick={() => undo.mutate()}>{t("lifecycle.cancel_change")}</Button></div>
          </div>
        ) : (data?.options.length ?? 0) === 0 ? (
          <p className="text-sm text-muted-foreground">{t("lifecycle.no_options")}</p>
        ) : (
          <div className="flex flex-col gap-3">
            <Select value={target} onValueChange={setTarget}>
              <SelectTrigger aria-label={t("lifecycle.change_plan")}><SelectValue placeholder={t("lifecycle.choose_plan")} /></SelectTrigger>
              <SelectContent>
                {data?.options.map((o) => <SelectItem key={o.product_id} value={o.product_id}>{o.name} · {money(o.amount)} ({tCode(`lifecycle.kind.${o.kind}`)})</SelectItem>)}
              </SelectContent>
            </Select>
            {opt && (
              <dl className="grid grid-cols-2 gap-x-4 gap-y-1 text-sm">
                <dt className="text-muted-foreground">{t("lifecycle.due_now")}</dt><dd className="font-medium tabular-nums">{money(opt.due_now)}</dd>
                {opt.effective_date && <><dt className="text-muted-foreground">{t("lifecycle.effective")}</dt><dd>{formatDate(opt.effective_date, lang)}</dd></>}
              </dl>
            )}
            <div>
              <ConfirmAction description={t("lifecycle.admin_confirm")} onConfirm={() => change.mutate()}>
                <Button size="sm" disabled={!opt || change.isPending}>{opt?.kind === "downgrade" ? t("lifecycle.schedule_downgrade") : t("lifecycle.upgrade_now")}</Button>
              </ConfirmAction>
            </div>
          </div>
        )}
      </DialogContent>
    </Dialog>
  );
}

/** Pending client cancellation on the admin services list (includes stored reason). */
export function AdminCancellationDialog({ service }: { service: Service }) {
  const { t, tCode, lang } = useI18n();
  const [open, setOpen] = useState(false);
  const base = `/admin/services/${service.id}`;
  const { data } = useQuery({
    queryKey: ["admin", "services", service.id, "lifecycle"],
    queryFn: () => api<Lifecycle>(`${base}/lifecycle`),
    enabled: open,
  });
  const c = data?.cancellation;
  if (["terminated", "cancelled", "fraud"].includes(service.status)) return null;
  const label = c ? cancelReasonLabel(c) : "";
  return (
    <Dialog open={open} onOpenChange={setOpen}>
      <DialogTrigger asChild>
        <Button size="sm" variant="ghost"><XCircleIcon aria-hidden />{t("lifecycle.cancellation")}</Button>
      </DialogTrigger>
      <DialogContent className="sm:max-w-md">
        <DialogHeader><DialogTitle>{t("lifecycle.cancellation")}</DialogTitle></DialogHeader>
        {c ? (
          <>
            <p className="text-sm">
              <Badge variant="secondary">{tCode(`lifecycle.cancel_status.${c.status}`)}</Badge>{" "}
              {tCode(`lifecycle.cancel_kind.${c.kind}`)}
              {c.effective_date ? ` · ${formatDate(c.effective_date, lang)}` : ""}
            </p>
            {label ? <p className="text-sm text-muted-foreground">{t("lifecycle.reason")}: {label}</p> : null}
          </>
        ) : (
          <p className="text-sm text-muted-foreground">{t("lifecycle.no_requests")}</p>
        )}
      </DialogContent>
    </Dialog>
  );
}
import { ArrowsDownUpIcon } from "@phosphor-icons/react";
import { Separator } from "@/components/ui/separator";
import type { TranslationKey } from "@/lib/i18n-core";
import { OptionField, type ConfigSel } from "@/pages/client/services/Order";
import { OPEN_CHANGE, configSelection, type Lifecycle, type OptionQuote } from "@/pages/client/services/ServiceManage";
function applyLabel(kind: OptionQuote["kind"] | undefined, t: (k: TranslationKey) => string) {
  if (kind === "downgrade") return t("lifecycle.schedule_downgrade");
  if (kind === "change") return t("lifecycle.apply_options");
  return t("lifecycle.upgrade_now");
/** Admin: move a customer's service to another plan or change configurable options. */
  const [optSel, setOptSel] = useState<ConfigSel>({});
  const [optSeed, setOptSeed] = useState<string | null>(null);
  const [optQuote, setOptQuote] = useState<OptionQuote | null>(null);
  const productOptions = data?.product_options ?? [];
  const seedKey = open && data ? `${service.id}:${JSON.stringify(data.config ?? {})}` : null;
  if (seedKey !== optSeed) {
    setOptSeed(seedKey);
    setOptSel(seedKey && data ? configSelection(data.product_options ?? [], data.config) : {});
    setOptQuote(null);
  }
  const done = () => { setError(null); setTarget(""); setOptQuote(null); void qc.invalidateQueries({ queryKey: ["admin"] }); };
  const quoteOpts = useMutation({
    mutationFn: () => api<OptionQuote>(`${base}/options/quote`, { method: "POST", body: { config: optSel } }),
    onSuccess: (q) => setOptQuote(q),
    onError: fail,
  const changeOpts = useMutation({
    mutationFn: () => api(`${base}/options/change`, { method: "POST", body: { config: optSel } }),
    onSuccess: done,
    onError: fail,
  const undoOpts = useMutation({ mutationFn: () => api(`${base}/options/change`, { method: "DELETE" }), onSuccess: done, onError: fail });
  const pendingOpts = data?.option_changes?.find((c) => OPEN_CHANGE.includes(c.status));
        <section className="flex flex-col gap-3">
          <h3 className="text-sm font-medium">{t("lifecycle.change_plan")}</h3>
          {pending ? (
            <div className="flex flex-col gap-2 text-sm">
              <p>
                <Badge variant="secondary">{tCode(`lifecycle.status.${pending.status}`)}</Badge>{" "}
                {pending.to_product_name}
                {pending.effective_date ? ` · ${t("lifecycle.effective")} ${formatDate(pending.effective_date, lang)}` : ""}
              </p>
              <div><Button size="sm" variant="outline" disabled={undo.isPending} onClick={() => undo.mutate()}>{t("lifecycle.cancel_change")}</Button></div>
          ) : pendingOpts ? (
            <p className="text-sm text-muted-foreground">{t("lifecycle.plan_blocked")}</p>
          ) : (data?.options.length ?? 0) === 0 ? (
            <p className="text-sm text-muted-foreground">{t("lifecycle.no_options")}</p>
          ) : (
            <div className="flex flex-col gap-3">
              <Select value={target} onValueChange={setTarget}>
                <SelectTrigger aria-label={t("lifecycle.change_plan")}><SelectValue placeholder={t("lifecycle.choose_plan")} /></SelectTrigger>
                <SelectContent>
                  {data?.options.map((o) => <SelectItem key={o.product_id} value={o.product_id}>{o.name} · {money(o.amount)} ({tCode(`lifecycle.kind.${o.kind}`)})</SelectItem>)}
                </SelectContent>
              </Select>
              {opt && (
                <dl className="grid grid-cols-2 gap-x-4 gap-y-1 text-sm">
                  <dt className="text-muted-foreground">{t("lifecycle.due_now")}</dt><dd className="font-medium tabular-nums">{money(opt.due_now)}</dd>
                  {opt.effective_date && <><dt className="text-muted-foreground">{t("lifecycle.effective")}</dt><dd>{formatDate(opt.effective_date, lang)}</dd></>}
                </dl>
              )}
              <div>
                <ConfirmAction description={t("lifecycle.admin_confirm")} onConfirm={() => change.mutate()}>
                  <Button size="sm" disabled={!opt || change.isPending}>{opt?.kind === "downgrade" ? t("lifecycle.schedule_downgrade") : t("lifecycle.upgrade_now")}</Button>
                </ConfirmAction>
              </div>
          )}
        </section>
        {productOptions.length > 0 && (
            <Separator />
            <section className="flex flex-col gap-3">
              <h3 className="text-sm font-medium">{t("lifecycle.change_options")}</h3>
              {pendingOpts ? (
                <div className="flex flex-col gap-2 text-sm">
                  <p>
                    <Badge variant="secondary">{tCode(`lifecycle.status.${pendingOpts.status}`)}</Badge>{" "}
                    {money(pendingOpts.old_amount)} → {money(pendingOpts.new_amount)}
                    {pendingOpts.effective_date ? ` · ${t("lifecycle.effective")} ${formatDate(pendingOpts.effective_date, lang)}` : ""}
                  </p>
                  {pendingOpts.status === "awaiting_payment" && <p className="text-muted-foreground">{t("lifecycle.pay_invoice")}</p>}
                  <div><Button size="sm" variant="outline" disabled={undoOpts.isPending} onClick={() => undoOpts.mutate()}>{t("lifecycle.cancel_change")}</Button></div>
                </div>
              ) : pending ? (
                <p className="text-sm text-muted-foreground">{t("lifecycle.options_blocked")}</p>
              ) : (
                <>
                  {productOptions.map((o) => (
                    <OptionField
                      key={o.id}
                      o={{
                        id: o.id,
                        name: o.name,
                        required: o.required,
                        option_type: (o.option_type as "dropdown" | "radio" | "quantity" | "yesno") || "dropdown",
                        qty_min: o.qty_min,
                        qty_max: o.qty_max,
                        choices: o.choices,
                      }}
                      value={optSel[o.id]}
                      onChange={(v) => { setOptSel((s) => { const next = { ...s }; if (v === undefined) delete next[o.id]; else next[o.id] = v; return next; }); setOptQuote(null); }}
                      currency={service.currency}
                      cycle={service.cycle}
                    />
                  ))}
                  {optQuote && (
                    <dl className="grid grid-cols-2 gap-x-4 gap-y-1 text-sm">
                      <dt className="text-muted-foreground">{t("lifecycle.due_now")}</dt><dd className="font-medium tabular-nums">{money(optQuote.due_now)}</dd>
                      {optQuote.effective_date && <><dt className="text-muted-foreground">{t("lifecycle.effective")}</dt><dd>{formatDate(optQuote.effective_date, lang)}</dd></>}
                    </dl>
                  )}
                  <div className="flex flex-wrap gap-2">
                    <Button size="sm" variant="outline" disabled={quoteOpts.isPending || Object.keys(optSel).length === 0} onClick={() => quoteOpts.mutate()}>{t("lifecycle.quote_options")}</Button>
                    <ConfirmAction description={t("lifecycle.admin_options_confirm")} onConfirm={() => changeOpts.mutate()}>
                      <Button size="sm" disabled={!optQuote || changeOpts.isPending}>{applyLabel(optQuote?.kind, t)}</Button>
                    </ConfirmAction>
                  </div>
                </>
              )}
            </section>
import { OPEN_CHANGE, QuoteSummary, applyPlanLabel, type Lifecycle, type PlanQuote } from "@/pages/client/services/ServiceManage";
  const [planQuote, setPlanQuote] = useState<PlanQuote | null>(null);
  const done = () => { setError(null); setTarget(""); setPlanQuote(null); void qc.invalidateQueries({ queryKey: ["admin"] }); };
  const quotePlan = useMutation({
    mutationFn: () => api<PlanQuote>(`${base}/change/quote`, { method: "POST", body: { product_id: target } }),
    onSuccess: (q) => setPlanQuote(q),
  const quotedForTarget = planQuote && planQuote.to_product_id === target ? planQuote : null;
            <Select value={target} onValueChange={(v) => { setTarget(v); setPlanQuote(null); }}>
            {quotedForTarget && <QuoteSummary quote={quotedForTarget} money={money} lang={lang} t={t} />}
            <div className="flex flex-wrap gap-2">
              <Button size="sm" variant="outline" disabled={!target || quotePlan.isPending} onClick={() => quotePlan.mutate()}>{t("lifecycle.quote_plan")}</Button>
                <Button size="sm" disabled={!quotedForTarget || change.isPending}>{applyPlanLabel(quotedForTarget?.kind, t)}</Button>
  const { data, error: loadError, isError: loadFailed } = useQuery({ queryKey: key, queryFn: () => api<Lifecycle>(`${base}/lifecycle`), enabled: open });
  const loadMsg = loadFailed ? (loadError instanceof ApiError ? tCode(loadError.code) : t("error.internal")) : null;
    mutationFn: () => { setError(null); return api<PlanQuote>(`${base}/change/quote`, { method: "POST", body: { product_id: target } }); },
    onSuccess: (q) => { setError(null); setPlanQuote(q); },
  const change = useMutation({
    mutationFn: () => { setError(null); return api(`${base}/change`, { method: "POST", body: { product_id: target } }); },
        <FormError message={error ?? loadMsg} />
            <Select value={target} onValueChange={(v) => { setTarget(v); setPlanQuote(null); setError(null); }}>
            {target && !quotedForTarget && !quotePlan.isPending && (
              <p className="text-sm text-muted-foreground">{t("lifecycle.quote_required")}</p>
              <Button size="sm" variant="outline" disabled={!target || quotePlan.isPending} onClick={() => quotePlan.mutate()}>
                {quotePlan.isPending ? t("lifecycle.quoting") : t("lifecycle.quote_plan")}
              </Button>
                <Button size="sm" disabled={!quotedForTarget || change.isPending || quotePlan.isPending}>{applyPlanLabel(quotedForTarget?.kind, t)}</Button>
