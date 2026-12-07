import { useEffect, useRef, useState } from "react";
import { PageHeader } from "@/components/PageHeader";
import { PageSkeleton } from "@/components/PageSkeleton";
import { Link, useNavigate, useParams, useSearchParams } from "react-router";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { CheckCircleIcon, CoinsIcon, CreditCardIcon, HourglassIcon, XCircleIcon } from "@phosphor-icons/react";
import { useCrumb } from "@/lib/crumb";
import { Button } from "@/components/ui/button";
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "@/components/ui/card";
import { Label } from "@/components/ui/label";
import { Switch } from "@/components/ui/switch";
import { FormError } from "@/components/Field";
import { api, ApiError } from "@/lib/api";
import { formatMoney } from "@/lib/billing/billing";
import { applicable, cmpDec } from "@/lib/billing/credit";
import { useI18n } from "@/lib/i18n";
import { BankInstructions } from "@/pages/client/billing/InvoiceDetail";

interface Option { id: string; kind: string; name: string }
interface Eligible {
  items: Option[]
  currency: string
  amount: string
  status: string
  credit_available?: string
  apply_credit_default?: boolean
}
type PayInit = { type: "redirect"; url: string } | { type: "instructions"; text: string; reference: string; amount: string; currency: string };
interface Bank { beneficiary: string; iban: string; bic: string; bank_name: string; note: string }
interface Outcome { status: string; invoice_id: string }
interface PayResult {
  paid?: boolean
  credit_applied?: string
  init?: PayInit
  bank?: Bank | null
}

export function ClientPayInvoicePage() {
  const { id = "" } = useParams();
  const [params] = useSearchParams();
  const nav = useNavigate();
  const { t, tCode, lang } = useI18n();
  const qc = useQueryClient();
  const [error, setError] = useState<string | null>(null);
  const [instructions, setInstructions] = useState<(Extract<PayInit, { type: "instructions" }> & { bank: Bank | null }) | null>(null);
  const [applyCredit, setApplyCredit] = useState<boolean | null>(null);
  const { data } = useQuery({ queryKey: ["client", "invoice-gateways", id], queryFn: () => api<Eligible>(`/client/invoices/${id}/gateways`) });
  useCrumb(t("billing.pay"));
  const wantCredit = applyCredit ?? data?.apply_credit_default ?? false;
  const creditAvail = data?.credit_available ?? "0";
  const usable = data ? applicable(creditAvail, data.amount) : "0";
  const afterPay = (r: PayResult) => {
    setError(null);
    void qc.invalidateQueries({ queryKey: ["client"] });
    if (r.paid) {
      nav(`/invoices/${id}`, { replace: true });
      return;
    }
    if (r.init?.type === "redirect") window.location.assign(r.init.url);
    else if (r.init?.type === "instructions") setInstructions({ ...r.init, bank: r.bank ?? null });
  };
  const fail = (e: unknown) => setError(e instanceof ApiError ? tCode(e.code) : t("error.internal"));
  const pay = useMutation({
    mutationFn: (gateway: string) => api<PayResult>(`/client/invoices/${id}/pay`, { method: "POST", body: { gateway, apply_credit: wantCredit } }),
    onSuccess: afterPay,
    onError: fail,
  });
  const payCredit = useMutation({
    mutationFn: () => api<PayResult>(`/client/invoices/${id}/apply-credit`, { method: "POST", body: {} }),
    onSuccess: () => afterPay({ paid: true }),
    onError: fail,
  });
  const pending = pay.isPending || payCredit.isPending;
  const paymentId = params.get("payment");
  const returning = params.get("return") === "1" && !!paymentId;
  const complete = useMutation({
    mutationFn: () => api<Outcome>(`/client/payments/${paymentId}/complete`, { method: "POST", body: { query: Object.fromEntries(params.entries()) } }),
    onSuccess: () => void qc.invalidateQueries({ queryKey: ["client"] }),
  });
  const fired = useRef(false);
  useEffect(() => { if (returning && !fired.current) { fired.current = true; complete.mutate(); } }, [returning, complete]);

  const back = <Button asChild variant="outline" className="min-h-11 sm:min-h-9"><Link to={`/invoices/${id}`}>{t("pay.back")}</Link></Button>;
  if (returning) {
    const st = complete.data?.status;
    const [Icon, title, hint] = complete.isPending || !complete.data && !complete.isError
      ? [HourglassIcon, t("pay.checking"), t("pay.checking_hint")]
      : complete.isError || st === "failed" ? [XCircleIcon, t("pay.failed"), t("pay.failed_hint")]
      : st === "succeeded" ? [CheckCircleIcon, t("pay.succeeded"), t("pay.succeeded_hint")]
      : [HourglassIcon, t("pay.pending"), t("pay.pending_hint")];
    return (
      <Card className="mx-auto w-full max-w-lg" data-testid="pay-outcome">
        <CardHeader className="items-center text-center"><Icon aria-hidden className="size-10" /><CardTitle>{title}</CardTitle><CardDescription>{hint}</CardDescription></CardHeader>
        <CardContent className="flex justify-center">{back}</CardContent>
      </Card>
    );
  }
  if (!data) return <PageSkeleton />;
  return (
    <div className="mx-auto flex w-full max-w-lg flex-col gap-6">
    <PageHeader title={t("billing.pay")}
      description={<>{t("pay.amount_due")}: <span className="font-semibold tabular-nums text-foreground">{formatMoney(data.amount, data.currency, lang)}</span></>} />
    <Card>
      <CardContent className="flex flex-col gap-3">
        {params.get("cancelled") === "1" && <p className="rounded-md border bg-muted p-3 text-sm">{t("pay.cancelled")}</p>}
        <FormError message={error} />
        {cmpDec(usable, "0") > 0 && (
          <div className="flex items-start justify-between gap-4 rounded-md border p-3" data-testid="pay-apply-credit">
            <div className="flex flex-col gap-1">
              <Label htmlFor="pay-apply-credit" className="flex items-center gap-2"><CoinsIcon aria-hidden className="size-4" />{t("credit.pay_apply")}</Label>
              <p className="text-sm text-muted-foreground">{t("credit.pay_apply_hint", { amount: formatMoney(usable, data.currency, lang) })}</p>
            </div>
            <Switch id="pay-apply-credit" checked={wantCredit} onCheckedChange={(v) => setApplyCredit(v)} />
          </div>
        )}
        {data.status !== "unpaid" ? <p className="text-sm text-muted-foreground">{t("pay.not_payable")}</p> : data.items.length === 0 && cmpDec(usable, "0") <= 0 ? (
          <p className="text-sm text-muted-foreground" data-testid="no-gateways">{t("billing.no_gateways")}</p>
        ) : (
          <div className="flex flex-col gap-2 [&_button]:min-h-11 sm:[&_button]:min-h-9" data-testid="gateway-options">
            {wantCredit && cmpDec(usable, data.amount) >= 0 && (
              <Button data-testid="pay-with-credit" disabled={pending} onClick={() => payCredit.mutate()}>
                <CoinsIcon aria-hidden />{t("credit.apply", { amount: formatMoney(usable, data.currency, lang) })}
              </Button>
            )}
            {data.items.map((g, i) => (
              <Button key={g.id} variant={i === 0 && !(wantCredit && cmpDec(usable, data.amount) >= 0) ? "default" : "outline"} className="justify-start" disabled={pending} onClick={() => pay.mutate(g.id)}>
                <CreditCardIcon aria-hidden />{g.name}
              </Button>
            ))}
          </div>
        )}
        {instructions && <BankInstructions i={instructions} />}
        <div>{back}</div>
      </CardContent>
    </Card>
    </div>
  );
}
