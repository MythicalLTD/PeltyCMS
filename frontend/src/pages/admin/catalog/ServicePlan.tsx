import { useState } from "react";
import { ArrowsDownUpIcon } from "@phosphor-icons/react";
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
import { OPEN_CHANGE, QuoteSummary, applyPlanLabel, type Lifecycle, type PlanQuote } from "@/pages/client/services/ServiceManage";

/** Admin: move a customer's service to another plan (upgrade invoices, downgrade schedules). */
export function AdminPlanChangeDialog({ service }: { service: Service }) {
  const { t, tCode, lang } = useI18n();
  const qc = useQueryClient();
  const [open, setOpen] = useState(false);
  const [target, setTarget] = useState("");
  const [planQuote, setPlanQuote] = useState<PlanQuote | null>(null);
  const [error, setError] = useState<string | null>(null);
  const base = `/admin/services/${service.id}`;
  const key = ["admin", "services", service.id, "lifecycle"];
  const { data, error: loadError, isError: loadFailed } = useQuery({ queryKey: key, queryFn: () => api<Lifecycle>(`${base}/lifecycle`), enabled: open });
  const done = () => { setError(null); setTarget(""); setPlanQuote(null); void qc.invalidateQueries({ queryKey: ["admin"] }); };
  const fail = (e: unknown) => setError(e instanceof ApiError ? tCode(e.code) : t("error.internal"));
  const loadMsg = loadFailed ? (loadError instanceof ApiError ? tCode(loadError.code) : t("error.internal")) : null;
  const quotePlan = useMutation({
    mutationFn: () => { setError(null); return api<PlanQuote>(`${base}/change/quote`, { method: "POST", body: { product_id: target } }); },
    onSuccess: (q) => { setError(null); setPlanQuote(q); },
    onError: fail,
  });
  const change = useMutation({
    mutationFn: () => { setError(null); return api(`${base}/change`, { method: "POST", body: { product_id: target } }); },
    onSuccess: done,
    onError: fail,
  });
  const undo = useMutation({ mutationFn: () => api(`${base}/change`, { method: "DELETE" }), onSuccess: done, onError: fail });
  const pending = data?.changes.find((c) => OPEN_CHANGE.includes(c.status));
  const quotedForTarget = planQuote && planQuote.to_product_id === target ? planQuote : null;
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
        <FormError message={error ?? loadMsg} />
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
            <Select value={target} onValueChange={(v) => { setTarget(v); setPlanQuote(null); setError(null); }}>
              <SelectTrigger aria-label={t("lifecycle.change_plan")}><SelectValue placeholder={t("lifecycle.choose_plan")} /></SelectTrigger>
              <SelectContent>
                {data?.options.map((o) => <SelectItem key={o.product_id} value={o.product_id}>{o.name} · {money(o.amount)} ({tCode(`lifecycle.kind.${o.kind}`)})</SelectItem>)}
              </SelectContent>
            </Select>
            {target && !quotedForTarget && !quotePlan.isPending && (
              <p className="text-sm text-muted-foreground">{t("lifecycle.quote_required")}</p>
            )}
            {quotedForTarget && <QuoteSummary quote={quotedForTarget} money={money} lang={lang} t={t} />}
            <div className="flex flex-wrap gap-2">
              <Button size="sm" variant="outline" disabled={!target || quotePlan.isPending} onClick={() => quotePlan.mutate()}>
                {quotePlan.isPending ? t("lifecycle.quoting") : t("lifecycle.quote_plan")}
              </Button>
              <ConfirmAction description={t("lifecycle.admin_confirm")} onConfirm={() => change.mutate()}>
                <Button size="sm" disabled={!quotedForTarget || change.isPending || quotePlan.isPending}>{applyPlanLabel(quotedForTarget?.kind, t)}</Button>
              </ConfirmAction>
            </div>
          </div>
        )}
      </DialogContent>
    </Dialog>
  );
}
