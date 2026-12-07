import { useState } from "react";
import { HandshakeIcon } from "@phosphor-icons/react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Button } from "@/components/ui/button";
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "@/components/ui/card";
import { Badge } from "@/components/ui/badge";
import { Dialog, DialogContent, DialogFooter, DialogHeader, DialogTitle, DialogTrigger } from "@/components/ui/dialog";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { Switch } from "@/components/ui/switch";
import { DataTable } from "@/components/DataTable";
import { ListCard } from "@/components/ListPage";
import { FormError } from "@/components/Field";
import { api, ApiError } from "@/lib/api";
import { formatDate, formatMoney } from "@/lib/billing/billing";
import type { Affiliate, AffiliateSettings, Payout } from "@/lib/p2";
import { useI18n } from "@/lib/i18n";
import { AffiliateExtrasAdmin } from "@/pages/admin/clients/AffiliateExtras";

function EditAffiliate({ a, onDone }: { a: Affiliate; onDone: () => void }) {
  const { t, tCode } = useI18n();
  const [open, setOpen] = useState(false);
  const [rate, setRate] = useState(a.commission_percent);
  const [active, setActive] = useState(a.status === "active");
  const [error, setError] = useState<string | null>(null);
  const save = useMutation({
    mutationFn: () => api(`/admin/affiliates/${a.id}`, { method: "PUT", body: { commission_percent: rate, status: active ? "active" : "suspended" } }),
    onSuccess: () => { setOpen(false); onDone(); },
    onError: (e) => setError(e instanceof ApiError ? tCode(e.code) : t("error.internal")),
  });
  return (
    <Dialog open={open} onOpenChange={setOpen}>
      <DialogTrigger asChild><Button size="sm" variant="outline">{t("common.edit")}</Button></DialogTrigger>
      <DialogContent>
        <DialogHeader><DialogTitle>{a.email}</DialogTitle></DialogHeader>
        <form className="grid gap-4" onSubmit={(e) => { e.preventDefault(); save.mutate(); }}>
          <FormError message={error} />
          <div className="grid gap-2"><Label htmlFor="a-rate">{t("affiliate.commission_percent")}</Label>
            <Input id="a-rate" inputMode="decimal" value={rate} onChange={(e) => setRate(e.target.value)} /></div>
          <div className="flex items-center justify-between rounded-md border p-3"><Label htmlFor="a-act">{t("coupons.active")}</Label>
            <Switch id="a-act" checked={active} onCheckedChange={setActive} /></div>
          <DialogFooter><Button type="submit" disabled={save.isPending}>{t("common.save")}</Button></DialogFooter>
        </form>
      </DialogContent>
    </Dialog>
  );
}

function PayoutSettings({ onSaved }: { onSaved: () => void }) {
  const { t, tCode } = useI18n();
  const [min, setMin] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const { data } = useQuery({
    queryKey: ["admin", "affiliates", "settings"],
    queryFn: () => api<AffiliateSettings>("/admin/affiliates/settings"),
  });
  const value = min ?? data?.min_payout ?? "0";
  const save = useMutation({
    mutationFn: () => api("/admin/affiliates/settings", { method: "PUT", body: { min_payout: value } }),
    onSuccess: () => { setError(null); setMin(null); onSaved(); },
    onError: (e) => setError(e instanceof ApiError ? tCode(e.code) : t("error.internal")),
  });
  return (
    <Card>
      <CardHeader>
        <CardTitle>{t("affiliate.payout_settings")}</CardTitle>
        <CardDescription>{t("affiliate.payout_settings_help")}</CardDescription>
      </CardHeader>
      <CardContent>
        <form className="flex flex-col gap-3 sm:flex-row sm:items-end" onSubmit={(e) => { e.preventDefault(); save.mutate(); }}>
          <div className="grid flex-1 gap-2 sm:max-w-xs">
            <Label htmlFor="aff-min">{t("affiliate.min_payout")}</Label>
            <Input id="aff-min" inputMode="decimal" value={value} onChange={(e) => setMin(e.target.value)} />
          </div>
          <Button type="submit" disabled={save.isPending || !data}>{t("common.save")}</Button>
        </form>
        <FormError message={error} />
      </CardContent>
    </Card>
  );
}

export function AdminAffiliatesPage() {
  const { t, tCode, lang } = useI18n();
  const qc = useQueryClient();
  const refresh = () => {
    void qc.invalidateQueries({ queryKey: ["admin", "affiliates"] });
  };
  const [error, setError] = useState<string | null>(null);
  const { data: payouts, isLoading } = useQuery({ queryKey: ["admin", "affiliates", "payouts"], queryFn: () => api<{ items: Payout[] }>("/admin/affiliates/payouts") });
  const process = useMutation({
    mutationFn: ({ id, status }: { id: string; status: string }) => api(`/admin/affiliates/payouts/${id}`, { method: "POST", body: { status } }),
    onSuccess: () => { setError(null); refresh(); },
    onError: (e) => setError(e instanceof ApiError ? tCode(e.code) : t("error.internal")),
  });
  return (
    <div className="flex flex-col gap-4">
      <PayoutSettings onSaved={() => { void qc.invalidateQueries({ queryKey: ["admin", "affiliates", "settings"] }); void qc.invalidateQueries({ queryKey: ["client", "affiliate"] }); }} />
      <DataTable<Affiliate> title={t("affiliate.admin_title")} path="/admin/affiliates" queryKey={["admin", "affiliates", "list"]} emptyIcon={HandshakeIcon} emptyTitle={t("affiliate.admin_empty")}
        columns={[
          { header: t("affiliate.email"), primary: true, cell: (a) => a.email },
          { header: t("affiliate.code"), cell: (a) => <span className="font-mono">{a.code}</span> },
          { header: t("affiliate.commission_percent"), cell: (a) => `${Number(a.commission_percent)}%` },
          { header: t("affiliate.referrals"), cell: (a) => a.referrals },
          { header: t("billing.status"), cell: (a) => <Badge variant={a.status === "active" ? "default" : "secondary"}>{tCode(`affiliate.state.${a.status}`)}</Badge> },
          { header: "", cell: (a) => <div className="flex justify-end"><EditAffiliate a={a} onDone={refresh} /></div> },
        ]} />
      <FormError message={error} />
      <div className="flex flex-col gap-3">
        <Card className="gap-0 overflow-hidden py-0 shadow-sm"><CardHeader className="py-4"><CardTitle>{t("affiliate.payouts")}</CardTitle></CardHeader></Card>
        <ListCard<Payout> rows={payouts?.items} rowKey={(p) => p.id} loading={isLoading} emptyIcon={HandshakeIcon} emptyTitle={t("affiliate.no_payouts")}
          columns={[
            { header: t("affiliate.email"), primary: true, cell: (p) => p.email },
            { header: t("billing.amount"), cell: (p) => formatMoney(p.amount, p.currency, lang) },
            { header: t("billing.status"), cell: (p) => <Badge variant="outline">{tCode(`affiliate.status.${p.status}`)}</Badge> },
            { header: t("affiliate.date"), cell: (p) => formatDate(p.created_at, lang) },
            { header: "", cell: (p) => {
              if (p.status === "requested") {
                return (
                  <div className="flex justify-end gap-1">
                    <Button size="sm" variant="outline" onClick={() => process.mutate({ id: p.id, status: "rejected" })}>{t("affiliate.reject")}</Button>
                    <Button size="sm" variant="outline" onClick={() => process.mutate({ id: p.id, status: "approved" })}>{t("affiliate.approve")}</Button>
                    <Button size="sm" onClick={() => process.mutate({ id: p.id, status: "paid" })}>{t("affiliate.mark_paid")}</Button>
                  </div>
                );
              }
              if (p.status === "approved") {
                return (
                  <div className="flex justify-end gap-1">
                    <Button size="sm" variant="outline" onClick={() => process.mutate({ id: p.id, status: "rejected" })}>{t("affiliate.reject")}</Button>
                    <Button size="sm" onClick={() => process.mutate({ id: p.id, status: "paid" })}>{t("affiliate.mark_paid")}</Button>
                  </div>
                );
              }
              return null;
            } },
          ]} />
      </div>
      <AffiliateExtrasAdmin />
    </div>
  );
}
import { Card, CardHeader, CardTitle } from "@/components/ui/card";
import type { Affiliate, AffiliateField, Payout } from "@/lib/p2";
import { FieldInputs } from "@/pages/admin/clients/ClientExtras";
  const [vals, setVals] = useState<Record<string, string> | null>(null);
  const fields = useQuery({
    queryKey: ["admin", "affiliates", a.id, "fields"],
    enabled: open,
    queryFn: () => api<{ fields: AffiliateField[]; values: Record<string, string> }>(`/admin/affiliates/${a.id}/fields`),
    mutationFn: async () => {
      await api(`/admin/affiliates/${a.id}`, { method: "PUT", body: { commission_percent: rate, status: active ? "active" : "suspended" } });
      if (vals) await api(`/admin/affiliates/${a.id}/fields`, { method: "PUT", body: { values: vals } });
    },
    onSuccess: () => { setOpen(false); setVals(null); onDone(); },
  const current = vals ?? fields.data?.values ?? {};
    <Dialog open={open} onOpenChange={(o) => { setOpen(o); if (o) { setRate(a.commission_percent); setActive(a.status === "active"); setVals(null); setError(null); } }}>
      <DialogContent className="max-h-[90vh] overflow-y-auto">
          {(fields.data?.fields?.length ?? 0) > 0 && (
            <div className="grid gap-3">
              <Label>{t("affiliate.signup_fields")}</Label>
              <FieldInputs fields={fields.data!.fields} values={current} onChange={setVals} />
            </div>
          )}
  const refresh = () => void qc.invalidateQueries({ queryKey: ["admin", "affiliates"] });
            { header: "", cell: (p) => p.status === "requested" ? (
              <div className="flex justify-end gap-1">
                <Button size="sm" variant="outline" onClick={() => process.mutate({ id: p.id, status: "rejected" })}>{t("affiliate.reject")}</Button>
                <Button size="sm" onClick={() => process.mutate({ id: p.id, status: "paid" })}>{t("affiliate.mark_paid")}</Button>
              </div>) : null },
