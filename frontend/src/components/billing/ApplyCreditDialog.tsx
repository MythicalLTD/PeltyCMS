import { useState, type ReactNode } from "react";
import { toast } from "sonner";
import { CoinsIcon } from "@phosphor-icons/react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Button } from "@/components/ui/button";
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle, DialogTrigger } from "@/components/ui/dialog";
import { Field, FormError } from "@/components/Field";
import { api, ApiError } from "@/lib/api";
import { formatMoney } from "@/lib/billing/billing";
import {
  applicable,
  applyCreditBody,
  creditIn,
  isApplyAmount,
  type CreditState,
} from "@/lib/billing/credit";
import { useI18n } from "@/lib/i18n";

/** Staff: apply some or all of a customer's credit to an unpaid invoice. */
export function ApplyCreditDialog({
  invoiceId,
  customerId,
  currency,
  balance,
  trigger,
  onApplied,
}: {
  invoiceId: string;
  customerId: string;
  currency: string;
  balance: string;
  trigger?: ReactNode;
  onApplied?: () => void;
}) {
  const { t, tCode, lang } = useI18n();
  const qc = useQueryClient();
  const [open, setOpen] = useState(false);
  const [amount, setAmount] = useState("");
  const [error, setError] = useState<string | null>(null);
  const credit = useQuery({
    queryKey: ["admin", "credit", customerId],
    enabled: open,
    queryFn: () => api<CreditState>(`/admin/customers/${customerId}/credit`),
  });
  const creditBal = creditIn(credit.data, currency);
  const available = applicable(creditBal, balance);
  const money = (v: string) => formatMoney(v, currency, lang);
  const save = useMutation({
    mutationFn: () =>
      api<{ amount: string; balance: string }>(`/admin/invoices/${invoiceId}/apply-credit`, {
        method: "POST",
        body: applyCreditBody(amount),
      }),
    onSuccess: (r) => {
      setOpen(false);
      setAmount("");
      setError(null);
      toast.success(t("credit.applied", { amount: money(r.amount) }));
      void qc.invalidateQueries({ queryKey: ["admin"] });
      onApplied?.();
    },
    onError: (e) => setError(e instanceof ApiError ? tCode(e.code) : t("error.internal")),
  });
  return (
    <Dialog open={open} onOpenChange={(o) => { setOpen(o); if (!o) { setError(null); setAmount(""); } }}>
      <DialogTrigger asChild>
        {trigger ?? (
          <Button size="sm" variant="secondary">
            <CoinsIcon aria-hidden />{t("credit.apply_admin")}
          </Button>
        )}
      </DialogTrigger>
      <DialogContent>
        <DialogHeader>
          <DialogTitle>{t("credit.apply_admin")}</DialogTitle>
          <DialogDescription>{t("credit.apply_hint", { amount: money(available) })}</DialogDescription>
        </DialogHeader>
        <form
          id="apply-credit"
          className="flex flex-col gap-3"
          onSubmit={(e) => {
            e.preventDefault();
            if (available === "0") { setError(t("error.insufficient_credit")); return; }
            if (!isApplyAmount(amount, available)) { setError(t("credit.invalid_amount")); return; }
            save.mutate();
          }}
        >
          <FormError message={error} />
          <p className="text-sm" data-testid="apply-credit-available">
            <span className="text-muted-foreground">{t("credit.available")}: </span>
            <span className="font-medium tabular-nums">{money(available)}</span>
          </p>
          <Field
            id="apply-credit-amount"
            label={t("credit.apply_amount")}
            inputMode="decimal"
            placeholder={t("credit.apply_full")}
            value={amount}
            onChange={(e) => setAmount(e.target.value)}
            hint={t("credit.apply_amount_hint")}
          />
        </form>
        <DialogFooter>
          <Button type="submit" form="apply-credit" disabled={save.isPending || available === "0"}>
            {t("credit.apply_admin")}
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
type Scope = "admin" | "client";
/** Apply some or all available credit to an unpaid invoice (staff or client). */
  scope,
  scope: Scope;
  /** Required for admin (loads that customer's credit). */
  customerId?: string;
  const creditKey = scope === "admin"
    ? ["admin", "credit", customerId]
    : ["client", "credit"];
    queryKey: creditKey,
    enabled: open && (scope === "client" || !!customerId),
    queryFn: () =>
      scope === "admin"
        ? api<CreditState>(`/admin/customers/${customerId}/credit`)
        : api<CreditState>("/client/credit"),
  const title = scope === "admin" ? t("credit.apply_admin") : t("credit.apply", { amount: money(available) });
      api<{ amount: string; balance: string }>(`/${scope}/invoices/${invoiceId}/apply-credit`, {
      void qc.invalidateQueries({ queryKey: [scope] });
      if (scope === "admin") void qc.invalidateQueries({ queryKey: ["admin", "credit", customerId] });
          <Button size="sm" variant="secondary" data-testid="apply-credit">
            <CoinsIcon aria-hidden />{title}
          id={`apply-credit-${scope}`}
            <span className="font-medium tabular-nums">{money(creditBal)}</span>
          <p className="text-sm" data-testid="apply-credit-invoice-due">
            <span className="text-muted-foreground">{t("billing.balance")}: </span>
            <span className="font-medium tabular-nums">{money(balance)}</span>
            id={`apply-credit-amount-${scope}`}
          {available !== "0" && (
            <Button
              type="button"
              variant="ghost"
              size="sm"
              className="self-start"
              data-testid="apply-credit-use-full"
              onClick={() => setAmount(available)}
            >
              {t("credit.apply_use_full", { amount: money(available) })}
            </Button>
          )}
          <Button type="submit" form={`apply-credit-${scope}`} data-testid="apply-credit-submit" disabled={save.isPending || available === "0"}>
  const creditKey = scope === "admin" ? ["admin", "credit", customerId] : ["client", "credit"];
  const submitLabel = scope === "admin" ? t("credit.apply_admin") : t("credit.apply", { amount: money(available) });
            <CoinsIcon aria-hidden />{submitLabel}
          <DialogTitle>{submitLabel}</DialogTitle>
            {submitLabel}
