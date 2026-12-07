import { useMutation, useQueryClient } from "@tanstack/react-query";
import { toast } from "sonner";
import { Badge } from "@/components/ui/badge";
import { Label } from "@/components/ui/label";
import { Switch } from "@/components/ui/switch";
import { api, ApiError } from "@/lib/api";
import { workspaceKey } from "@/lib/admin/customerWorkspace";
import { useI18n } from "@/lib/i18n";

/** Compact badge shown when a client is tax exempt (WHMCS-style flag). */
export function TaxExemptBadge({ exempt }: { exempt?: boolean }) {
  const { t } = useI18n();
  if (!exempt) return null;
  return <Badge variant="secondary">{t("billing.tax_exempt")}</Badge>;
}

type Props = {
  customerId: string;
  exempt: boolean;
  /** Compact switch for table rows; full row with hint on the profile card. */
  compact?: boolean;
  disabled?: boolean;
};

/** Staff toggle for the per-client tax exempt flag (`PATCH /admin/customers/:id`). */
export function TaxExemptToggle({ customerId, exempt, compact = false, disabled = false }: Props) {
  const { t, tCode } = useI18n();
  const qc = useQueryClient();
  const id = `tax-exempt-${customerId}`;
  const m = useMutation({
    mutationFn: (next: boolean) => api(`/admin/customers/${customerId}`, { method: "PATCH", body: { tax_exempt: next } }),
    onSuccess: () => {
      void qc.invalidateQueries({ queryKey: ["admin", "customers"] });
      void qc.invalidateQueries({ queryKey: workspaceKey(customerId) });
      toast.success(t("common.saved"));
    },
    onError: (e) => toast.error(e instanceof ApiError ? tCode(e.code) : t("error.internal")),
  });
  const switchEl = (
    <Switch
      id={id}
      size={compact ? "sm" : "default"}
      checked={exempt}
      disabled={disabled || m.isPending}
      onCheckedChange={(v) => m.mutate(v)}
      aria-label={t("billing.tax_exempt")}
    />
  );
  if (compact) {
    return (
      <div className="flex items-center gap-2">
        {switchEl}
        {exempt && <TaxExemptBadge exempt />}
      </div>
    );
  }
  return (
    <div className="flex items-start justify-between gap-4 rounded-lg border p-3">
      <div className="flex min-w-0 flex-col gap-1">
        <Label htmlFor={id} className="flex flex-wrap items-center gap-2">
          {t("billing.tax_exempt")}
          <TaxExemptBadge exempt={exempt} />
        </Label>
        <p className="text-sm text-muted-foreground">{t("admin.tax.exempt_hint")}</p>
      </div>
      {switchEl}
    </div>
  );
}
