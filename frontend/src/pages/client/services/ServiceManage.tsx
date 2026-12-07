import { useState } from "react";
import { ArrowsDownUpIcon, XCircleIcon } from "@phosphor-icons/react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Button } from "@/components/ui/button";
import { Badge } from "@/components/ui/badge";
import { Dialog, DialogContent, DialogHeader, DialogTitle, DialogTrigger } from "@/components/ui/dialog";
import { Label } from "@/components/ui/label";
import { Textarea } from "@/components/ui/textarea";
import { Separator } from "@/components/ui/separator";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import { FormError } from "@/components/Field";
import { ConfirmAction } from "@/components/ConfirmAction";
import { api, ApiError } from "@/lib/api";
import { formatDate, formatMoney, type Service } from "@/lib/billing/billing";
import { useI18n } from "@/lib/i18n";
import type { TranslationKey } from "@/lib/i18n-core";
import { Replaceable } from "@/components/plugin-ui/AddonSlots";
import { OptionField, type ConfigSel } from "./Order";

export interface ChangeOption { product_id: string; name: string; amount: string; kind: "upgrade" | "downgrade"; due_now: string; effective_date: string | null; proration: { days_remaining: number; days_total: number; credit: string; charge: string } | null }
export interface PlanChange { id: string; kind: string; to_product_name: string; status: string; effective_date: string | null; invoice_id: string | null }
export interface CancellationReason { id: string; label: string; requires_note: boolean; enabled?: boolean }
export interface CancelRequest {
  id: string;
  service_id: string;
  kind: "immediate" | "end_of_period";
  status: string;
  reason_id: string | null;
  reason_label: string | null;
  reason: string;
  effective_date: string | null;
  decision_note: string;
  created_at: string;
  product_name: string;
  customer_email: string;
}
export interface ProductOptionChoice { id: string; label: string; prices: { currency: string; cycle: string; amount: string }[] }
export interface ProductOption { id: string; name: string; required: boolean; option_type: string; qty_min: number; qty_max: number; choices: ProductOptionChoice[] }
export interface OptionChange { id: string; status: string; old_amount: string; new_amount: string; effective_date: string | null; invoice_id: string | null }
export interface OptionQuote { kind: "upgrade" | "downgrade" | "change"; old_amount: string; new_amount: string; due_now: string; effective_date: string | null; proration: ChangeOption["proration"]; labels: string[] }
export interface Lifecycle {
  options: ChangeOption[];
  changes: PlanChange[];
  option_changes?: OptionChange[];
  cancellation: CancelRequest | null;
  cancellation_reasons?: CancellationReason[];
  config?: Record<string, string | number>;
  product_options?: ProductOption[];
}

export function cancelReasonLabel(r: Pick<CancelRequest, "reason_label" | "reason">) {
  if (r.reason_label && r.reason) return `${r.reason_label}: ${r.reason}`;
  return r.reason_label || r.reason || "";
}

export const OPEN_CHANGE = ["awaiting_payment", "scheduled"];

/** Build a full selection from the service's stored config plus product defaults. */
export function configSelection(options: ProductOption[], config?: Record<string, string | number>): ConfigSel {
  const out: ConfigSel = {};
  for (const o of options) {
    const raw = config?.[o.id];
    if (raw === undefined || raw === null || raw === "") continue;
    out[o.id] = o.option_type === "quantity" ? Number(raw) : String(raw);
  }
  return out;
}

function applyLabel(kind: OptionQuote["kind"] | undefined, t: (k: TranslationKey) => string) {
  if (kind === "downgrade") return t("lifecycle.schedule_downgrade");
  if (kind === "change") return t("lifecycle.apply_options");
  return t("lifecycle.upgrade_now");
}

/** Upgrade/downgrade and cancellation request for one service (client side). */
export function ServiceManageDialog({ service }: { service: Service }) {
  const { t, tCode, lang } = useI18n();
  const qc = useQueryClient();
  const [open, setOpen] = useState(false);
  const [target, setTarget] = useState("");
  const [kind, setKind] = useState<"end_of_period" | "immediate">("end_of_period");
  const [reasonId, setReasonId] = useState("");
  const [reason, setReason] = useState("");
  const [error, setError] = useState<string | null>(null);
  const [optSel, setOptSel] = useState<ConfigSel>({});
  const [optSeed, setOptSeed] = useState<string | null>(null);
  const [optQuote, setOptQuote] = useState<OptionQuote | null>(null);
  const base = `/client/services/${service.id}`;
  const key = ["client", "services", service.id, "lifecycle"];
  const { data } = useQuery({ queryKey: key, queryFn: () => api<Lifecycle>(`${base}/lifecycle`), enabled: open });
  const productOptions = data?.product_options ?? [];
  const seedKey = open && data ? `${service.id}:${JSON.stringify(data.config ?? {})}` : null;
  if (seedKey !== optSeed) {
    setOptSeed(seedKey);
    setOptSel(seedKey && data ? configSelection(data.product_options ?? [], data.config) : {});
    setOptQuote(null);
  }
  const done = () => { setError(null); void qc.invalidateQueries({ queryKey: ["client"] }); setOptQuote(null); };
  const fail = (e: unknown) => setError(e instanceof ApiError ? tCode(e.code) : t("error.internal"));
  const change = useMutation({ mutationFn: () => api(`${base}/change`, { method: "POST", body: { product_id: target } }), onSuccess: () => { setTarget(""); done(); }, onError: fail });
  const undoChange = useMutation({ mutationFn: () => api(`${base}/change`, { method: "DELETE" }), onSuccess: done, onError: fail });
  const cancelReasons = data?.cancellation_reasons ?? [];
  const pickedReason = cancelReasons.find((r) => r.id === reasonId);
  const noteRequired = pickedReason?.requires_note ?? false;
  const cancelReady = cancelReasons.length > 0
    ? Boolean(reasonId) && (!noteRequired || reason.trim().length > 0)
    : reason.trim().length > 0;
  const cancel = useMutation({
    mutationFn: () => api(`${base}/cancellation`, {
      method: "POST",
      body: {
        kind,
        reason_id: reasonId || null,
        reason,
      },
    }),
    onSuccess: () => { setReasonId(""); setReason(""); done(); },
    onError: fail,
  });
  const withdraw = useMutation({ mutationFn: () => api(`${base}/cancellation`, { method: "DELETE" }), onSuccess: done, onError: fail });
  const quoteOpts = useMutation({
    mutationFn: () => api<OptionQuote>(`${base}/options/quote`, { method: "POST", body: { config: optSel } }),
    onSuccess: (q) => setOptQuote(q),
    onError: fail,
  });
  const changeOpts = useMutation({
    mutationFn: () => api(`${base}/options/change`, { method: "POST", body: { config: optSel } }),
    onSuccess: () => { done(); },
    onError: fail,
  });
  const undoOpts = useMutation({ mutationFn: () => api(`${base}/options/change`, { method: "DELETE" }), onSuccess: done, onError: fail });
  const pending = data?.changes.find((c) => OPEN_CHANGE.includes(c.status));
  const pendingOpts = data?.option_changes?.find((c) => OPEN_CHANGE.includes(c.status));
  const opt = data?.options.find((o) => o.product_id === target);
  const money = (v: string) => formatMoney(v, service.currency, lang);
  const terminal = ["terminated", "cancelled", "fraud"].includes(service.status);
  if (terminal) return null;
  return (
    <Dialog open={open} onOpenChange={setOpen}>
      <DialogTrigger asChild><Button size="sm" variant="ghost"><ArrowsDownUpIcon aria-hidden />{t("lifecycle.manage")}</Button></DialogTrigger>
      <DialogContent className="max-h-[90dvh] overflow-y-auto sm:max-w-lg">
        <DialogHeader><DialogTitle>{service.product_name}</DialogTitle></DialogHeader>
        <FormError message={error} />
        <Replaceable section="change-plan" ctx={{ service_id: service.id, status: service.status }}><section className="flex flex-col gap-3">
          <h3 className="text-sm font-medium">{t("lifecycle.change_plan")}</h3>
          {pending ? (
            <div className="flex flex-col gap-2 text-sm">
              <p>
                <Badge variant="secondary">{tCode(`lifecycle.status.${pending.status}`)}</Badge>{" "}
                {pending.to_product_name}
                {pending.effective_date ? ` · ${t("lifecycle.effective")} ${formatDate(pending.effective_date, lang)}` : ""}
              </p>
              {pending.status === "awaiting_payment" && <p className="text-muted-foreground">{t("lifecycle.pay_invoice")}</p>}
              <div><Button size="sm" variant="outline" disabled={undoChange.isPending} onClick={() => undoChange.mutate()}>{t("lifecycle.cancel_change")}</Button></div>
            </div>
          ) : pendingOpts ? (
            <p className="text-sm text-muted-foreground">{t("lifecycle.plan_blocked")}</p>
          ) : (data?.options.length ?? 0) === 0 ? (
            <p className="text-sm text-muted-foreground">{t("lifecycle.no_options")}</p>
          ) : (
            <>
              <Select value={target} onValueChange={setTarget}>
                <SelectTrigger aria-label={t("lifecycle.change_plan")}><SelectValue placeholder={t("lifecycle.choose_plan")} /></SelectTrigger>
                <SelectContent>
                  {data?.options.map((o) => <SelectItem key={o.product_id} value={o.product_id}>{o.name} · {money(o.amount)} ({tCode(`lifecycle.kind.${o.kind}`)})</SelectItem>)}
                </SelectContent>
              </Select>
              {opt && (
                <dl className="grid grid-cols-2 gap-x-4 gap-y-1 text-sm">
                  {opt.proration && <>
                    <dt className="text-muted-foreground">{t("lifecycle.days_left")}</dt><dd>{opt.proration.days_remaining} / {opt.proration.days_total}</dd>
                    <dt className="text-muted-foreground">{t("lifecycle.credit")}</dt><dd className="tabular-nums">−{money(opt.proration.credit)}</dd>
                    <dt className="text-muted-foreground">{t("lifecycle.charge")}</dt><dd className="tabular-nums">{money(opt.proration.charge)}</dd>
                  </>}
                  <dt className="text-muted-foreground">{t("lifecycle.due_now")}</dt><dd className="font-medium tabular-nums">{money(opt.due_now)}</dd>
                  {opt.effective_date && <><dt className="text-muted-foreground">{t("lifecycle.effective")}</dt><dd>{formatDate(opt.effective_date, lang)}</dd></>}
                </dl>
              )}
              <div><Button size="sm" disabled={!opt || change.isPending} onClick={() => change.mutate()}>{opt?.kind === "downgrade" ? t("lifecycle.schedule_downgrade") : t("lifecycle.upgrade_now")}</Button></div>
            </>
          )}
        </section></Replaceable>
        {productOptions.length > 0 && (
          <>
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
                      {optQuote.proration && <>
                        <dt className="text-muted-foreground">{t("lifecycle.days_left")}</dt><dd>{optQuote.proration.days_remaining} / {optQuote.proration.days_total}</dd>
                        <dt className="text-muted-foreground">{t("lifecycle.credit")}</dt><dd className="tabular-nums">−{money(optQuote.proration.credit)}</dd>
                        <dt className="text-muted-foreground">{t("lifecycle.charge")}</dt><dd className="tabular-nums">{money(optQuote.proration.charge)}</dd>
                      </>}
                      <dt className="text-muted-foreground">{t("lifecycle.due_now")}</dt><dd className="font-medium tabular-nums">{money(optQuote.due_now)}</dd>
                      {optQuote.effective_date && <><dt className="text-muted-foreground">{t("lifecycle.effective")}</dt><dd>{formatDate(optQuote.effective_date, lang)}</dd></>}
                    </dl>
                  )}
                  <div className="flex flex-wrap gap-2">
                    <Button size="sm" variant="outline" disabled={quoteOpts.isPending || Object.keys(optSel).length === 0} onClick={() => quoteOpts.mutate()}>{t("lifecycle.quote_options")}</Button>
                    <Button size="sm" disabled={!optQuote || changeOpts.isPending} onClick={() => changeOpts.mutate()}>{applyLabel(optQuote?.kind, t)}</Button>
                  </div>
                </>
              )}
            </section>
          </>
        )}
        <Separator />
        <Replaceable section="cancellation" ctx={{ service_id: service.id, status: service.status }}><section className="flex flex-col gap-3">
          <h3 className="text-sm font-medium">{t("lifecycle.cancellation")}</h3>
          {data?.cancellation ? (
            <div className="flex flex-col gap-2 text-sm">
              <p>
                <Badge variant="secondary">{tCode(`lifecycle.cancel_status.${data.cancellation.status}`)}</Badge>{" "}
                {tCode(`lifecycle.cancel_kind.${data.cancellation.kind}`)}
                {data.cancellation.effective_date ? ` · ${formatDate(data.cancellation.effective_date, lang)}` : ""}
              </p>
              {cancelReasonLabel(data.cancellation) ? (
                <p className="text-muted-foreground">{t("lifecycle.reason")}: {cancelReasonLabel(data.cancellation)}</p>
              ) : null}
              <div><Button size="sm" variant="outline" disabled={withdraw.isPending} onClick={() => withdraw.mutate()}>{t("lifecycle.withdraw")}</Button></div>
            </div>
          ) : (
            <>
              <div className="grid gap-2">
                <Label htmlFor="cancel-kind">{t("lifecycle.when")}</Label>
                <Select value={kind} onValueChange={(v) => setKind(v as typeof kind)}>
                  <SelectTrigger id="cancel-kind"><SelectValue /></SelectTrigger>
                  <SelectContent>
                    <SelectItem value="end_of_period">{t("lifecycle.cancel_kind.end_of_period")}</SelectItem>
                    <SelectItem value="immediate">{t("lifecycle.cancel_kind.immediate")}</SelectItem>
                  </SelectContent>
                </Select>
              </div>
              {cancelReasons.length > 0 ? (
                <div className="grid gap-2">
                  <Label htmlFor="cancel-reason-id">{t("lifecycle.cancel_reason_pick")}</Label>
                  <Select value={reasonId} onValueChange={setReasonId}>
                    <SelectTrigger id="cancel-reason-id"><SelectValue placeholder={t("lifecycle.cancel_reason_pick")} /></SelectTrigger>
                    <SelectContent>
                      {cancelReasons.map((r) => <SelectItem key={r.id} value={r.id}>{r.label}</SelectItem>)}
                    </SelectContent>
                  </Select>
                </div>
              ) : null}
              <div className="grid gap-2">
                <Label htmlFor="cancel-reason">
                  {cancelReasons.length > 0
                    ? (noteRequired ? t("lifecycle.cancel_reason_note_required") : t("lifecycle.cancel_reason_note_optional"))
                    : t("lifecycle.reason")}
                </Label>
                <Textarea id="cancel-reason" maxLength={2000} value={reason} onChange={(e) => setReason(e.target.value)} />
              </div>
              <div>
                <ConfirmAction description={t("lifecycle.cancel_confirm")} onConfirm={() => cancel.mutate()}>
                  <Button size="sm" variant="destructive" disabled={cancel.isPending || !cancelReady}><XCircleIcon aria-hidden />{t("lifecycle.request_cancel")}</Button>
                </ConfirmAction>
              </div>
            </>
          )}
        </section></Replaceable>
      </DialogContent>
    </Dialog>
  );
}
export interface CancellationReason {
  label: string;
  requires_note: boolean;
  sort_order?: number;
  enabled?: boolean;
export interface OptionQuote { kind: "upgrade" | "downgrade"; old_amount: string; new_amount: string; due_now: string; effective_date: string | null; proration: ChangeOption["proration"]; labels: string[] }
  // When there is no free-text note we snapshot the catalog label into `reason`,
  // so avoid "Label: Label" when both fields match.
  if (r.reason_label && r.reason && r.reason !== r.reason_label) {
    return `${r.reason_label}: ${r.reason}`;
  const [optSel, setOptSel] = useState<Record<string, string>>({});
    onSuccess: () => { setOptSel({}); done(); },
                    <div key={o.id} className="grid gap-2">
                      <Label htmlFor={`opt-${o.id}`}>{o.name}</Label>
                      <Select
                        value={String(optSel[o.id] ?? data?.config?.[o.id] ?? "")}
                        onValueChange={(v) => { setOptSel((s) => ({ ...s, [o.id]: v })); setOptQuote(null); }}
                      >
                        <SelectTrigger id={`opt-${o.id}`}><SelectValue placeholder={t("lifecycle.choose_option")} /></SelectTrigger>
                        <SelectContent>
                          {o.choices.map((c) => <SelectItem key={c.id} value={c.id}>{c.label}</SelectItem>)}
                        </SelectContent>
                      </Select>
                    </div>
                    <Button size="sm" disabled={!optQuote || changeOpts.isPending} onClick={() => changeOpts.mutate()}>{optQuote?.kind === "downgrade" ? t("lifecycle.schedule_downgrade") : t("lifecycle.upgrade_now")}</Button>
export interface CancelRequest { id: string; service_id: string; kind: "immediate" | "end_of_period"; status: string; reason: string; effective_date: string | null; decision_note: string; created_at: string; product_name: string; customer_email: string }
export interface PlanQuoteLine { description: string; amount: string }
export interface PlanQuote {
  kind: "upgrade" | "downgrade";
  from_product_id: string;
  from_product_name: string;
  to_product_id: string;
  to_product_name: string;
  old_amount: string;
  new_amount: string;
  due_now: string;
  proration: ChangeOption["proration"];
  lines: PlanQuoteLine[];
export function applyPlanLabel(kind: PlanQuote["kind"] | OptionQuote["kind"] | undefined, t: (k: TranslationKey) => string) {
  return kind === "downgrade" ? t("lifecycle.schedule_downgrade") : t("lifecycle.upgrade_now");
/** Shared prorated plan/option quote summary (WHMCS-style preview). */
export function QuoteSummary({
  quote,
  money,
  lang,
  t,
}: {
  quote: Pick<PlanQuote, "kind" | "old_amount" | "new_amount" | "due_now" | "effective_date" | "proration"> & { lines?: PlanQuoteLine[]; from_product_name?: string; to_product_name?: string };
  money: (v: string) => string;
  lang: string;
  t: (k: TranslationKey) => string;
}) {
    <div className="flex flex-col gap-2 text-sm">
      {(quote.from_product_name || quote.to_product_name) && (
        <p>
          {quote.from_product_name}
          {" → "}
          {quote.to_product_name}
          {" · "}
          {money(quote.old_amount)} → {money(quote.new_amount)}
        </p>
      )}
      <dl className="grid grid-cols-2 gap-x-4 gap-y-1">
        {quote.proration && <>
          <dt className="text-muted-foreground">{t("lifecycle.days_left")}</dt><dd>{quote.proration.days_remaining} / {quote.proration.days_total}</dd>
          <dt className="text-muted-foreground">{t("lifecycle.credit")}</dt><dd className="tabular-nums">−{money(quote.proration.credit)}</dd>
          <dt className="text-muted-foreground">{t("lifecycle.charge")}</dt><dd className="tabular-nums">{money(quote.proration.charge)}</dd>
        </>}
        <dt className="text-muted-foreground">{t("lifecycle.recurring")}</dt><dd className="tabular-nums">{money(quote.new_amount)}</dd>
        <dt className="text-muted-foreground">{t("lifecycle.due_now")}</dt><dd className="font-medium tabular-nums">{money(quote.due_now)}</dd>
        {quote.effective_date && <><dt className="text-muted-foreground">{t("lifecycle.effective")}</dt><dd>{formatDate(quote.effective_date, lang)}</dd></>}
      </dl>
      {(quote.lines?.length ?? 0) > 0 && (
        <ul className="flex flex-col gap-1 border-t pt-2 text-muted-foreground">
          {quote.lines!.map((line, i) => (
            <li key={`${line.description}-${i}`} className="flex justify-between gap-3">
              <span>{line.description}</span>
              <span className="shrink-0 tabular-nums text-foreground">{money(line.amount)}</span>
            </li>
          ))}
        </ul>
      )}
    </div>
  const [planQuote, setPlanQuote] = useState<PlanQuote | null>(null);
  const done = () => { setError(null); void qc.invalidateQueries({ queryKey: ["client"] }); setOptQuote(null); setPlanQuote(null); };
  const quotePlan = useMutation({
    mutationFn: () => api<PlanQuote>(`${base}/change/quote`, { method: "POST", body: { product_id: target } }),
    onSuccess: (q) => setPlanQuote(q),
  const cancel = useMutation({ mutationFn: () => api(`${base}/cancellation`, { method: "POST", body: { kind, reason } }), onSuccess: () => { setReason(""); done(); }, onError: fail });
  const quotedForTarget = planQuote && planQuote.to_product_id === target ? planQuote : null;
              <Select value={target} onValueChange={(v) => { setTarget(v); setPlanQuote(null); }}>
              {quotedForTarget && <QuoteSummary quote={quotedForTarget} money={money} lang={lang} t={t} />}
              <div className="flex flex-wrap gap-2">
                <Button size="sm" variant="outline" disabled={!target || quotePlan.isPending} onClick={() => quotePlan.mutate()}>{t("lifecycle.quote_plan")}</Button>
                <Button size="sm" disabled={!quotedForTarget || change.isPending} onClick={() => change.mutate()}>{applyPlanLabel(quotedForTarget?.kind, t)}</Button>
                  {optQuote && <QuoteSummary quote={optQuote} money={money} lang={lang} t={t} />}
                    <Button size="sm" disabled={!optQuote || changeOpts.isPending} onClick={() => changeOpts.mutate()}>{applyPlanLabel(optQuote?.kind, t)}</Button>
                <Label htmlFor="cancel-reason">{t("lifecycle.reason")}</Label>
                  <Button size="sm" variant="destructive" disabled={cancel.isPending}><XCircleIcon aria-hidden />{t("lifecycle.request_cancel")}</Button>
  currency: string;
/** Sum of rounded quote lines; used to keep due_now and preview rows aligned. */
export function quoteLinesTotal(lines: PlanQuoteLine[]): number {
  return lines.reduce((s, l) => s + Number(l.amount), 0);
/** True when upgrade line amounts sum to due_now (within float noise). */
export function quoteMatchesDue(quote: Pick<PlanQuote, "due_now" | "lines">): boolean {
  return Math.abs(quoteLinesTotal(quote.lines) - Number(quote.due_now)) < 1e-9;
        <div className="flex flex-col gap-1 border-t pt-2">
          <p className="text-muted-foreground">{t("lifecycle.quote_lines")}</p>
          <ul className="flex flex-col gap-1 text-muted-foreground">
            {quote.lines!.map((line, i) => (
              <li key={`${line.description}-${i}`} className="flex justify-between gap-3">
                <span>{line.description}</span>
                <span className="shrink-0 tabular-nums text-foreground">{money(line.amount)}</span>
              </li>
            ))}
          </ul>
        </div>
  const { data, error: loadError, isError: loadFailed } = useQuery({ queryKey: key, queryFn: () => api<Lifecycle>(`${base}/lifecycle`), enabled: open });
  const loadMsg = loadFailed ? (loadError instanceof ApiError ? tCode(loadError.code) : t("error.internal")) : null;
    mutationFn: () => { setError(null); return api<PlanQuote>(`${base}/change/quote`, { method: "POST", body: { product_id: target } }); },
    onSuccess: (q) => { setError(null); setPlanQuote(q); },
  const change = useMutation({
    mutationFn: () => { setError(null); return api(`${base}/change`, { method: "POST", body: { product_id: target } }); },
    onSuccess: () => { setTarget(""); done(); },
    mutationFn: () => { setError(null); return api<OptionQuote>(`${base}/options/quote`, { method: "POST", body: { config: optSel } }); },
    onSuccess: (q) => { setError(null); setOptQuote(q); },
        <FormError message={error ?? loadMsg} />
              <Select value={target} onValueChange={(v) => { setTarget(v); setPlanQuote(null); setError(null); }}>
              {target && !quotedForTarget && !quotePlan.isPending && (
                <p className="text-sm text-muted-foreground">{t("lifecycle.quote_required")}</p>
                <Button size="sm" variant="outline" disabled={!target || quotePlan.isPending} onClick={() => quotePlan.mutate()}>
                  {quotePlan.isPending ? t("lifecycle.quoting") : t("lifecycle.quote_plan")}
                </Button>
                <Button size="sm" disabled={!quotedForTarget || change.isPending || quotePlan.isPending} onClick={() => change.mutate()}>{applyPlanLabel(quotedForTarget?.kind, t)}</Button>
