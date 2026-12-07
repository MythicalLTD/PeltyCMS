import { useState } from "react";
import { TrashIcon, XCircleIcon } from "@phosphor-icons/react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { toast } from "sonner";
import { DataTable } from "@/components/DataTable";
import { Button } from "@/components/ui/button";
import { Badge } from "@/components/ui/badge";
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "@/components/ui/card";
import { Checkbox } from "@/components/ui/checkbox";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import { FormError } from "@/components/Field";
import { ConfirmAction } from "@/components/ConfirmAction";
import { api, ApiError } from "@/lib/api";
import { formatDate } from "@/lib/billing/billing";
import { useI18n } from "@/lib/i18n";
import { cancelReasonLabel, type CancelRequest, type CancellationReason } from "@/pages/client/services/ServiceManage";

const STATUSES = ["pending", "approved", "rejected", "withdrawn", "completed"] as const;

export function AdminCancellationsPage() {
  const { t, tCode, lang } = useI18n();
  const qc = useQueryClient();
  const [status, setStatus] = useState<string>("pending");
  const [error, setError] = useState<string | null>(null);
  const decide = useMutation({
    mutationFn: ({ id, approve }: { id: string; approve: boolean }) => api(`/admin/cancellations/${id}/decide`, { method: "POST", body: { approve } }),
    onSuccess: () => { setError(null); void qc.invalidateQueries({ queryKey: ["admin", "cancellations"] }); },
    onError: (e) => setError(e instanceof ApiError ? tCode(e.code) : t("error.internal")),
  });
  return (
    <div className="flex flex-col gap-4">
      <FormError message={error} />
      <DataTable<CancelRequest>
        title={t("nav.cancellations")}
        emptyIcon={XCircleIcon} emptyTitle={t("lifecycle.no_requests")}
        path={`/admin/cancellations?status=${status}`}
        queryKey={["admin", "cancellations", status]}
        toolbar={
          <Select value={status} onValueChange={setStatus}>
            <SelectTrigger className="w-44" aria-label={t("billing.status")}><SelectValue /></SelectTrigger>
            <SelectContent>{STATUSES.map((s) => <SelectItem key={s} value={s}>{tCode(`lifecycle.cancel_status.${s}`)}</SelectItem>)}</SelectContent>
          </Select>
        }
        columns={[
          { header: t("billing.product"), cell: (r) => r.product_name },
          { header: t("lifecycle.customer"), cell: (r) => r.customer_email },
          { header: t("lifecycle.when"), cell: (r) => tCode(`lifecycle.cancel_kind.${r.kind}`) },
          { header: t("lifecycle.reason"), cell: (r) => <span className="line-clamp-2 max-w-xs text-muted-foreground">{cancelReasonLabel(r) || "-"}</span> },
          { header: t("billing.status"), cell: (r) => <Badge variant="secondary">{tCode(`lifecycle.cancel_status.${r.status}`)}</Badge> },
          { header: t("lifecycle.effective"), cell: (r) => (r.effective_date ? formatDate(r.effective_date, lang) : formatDate(r.created_at, lang)) },
          { header: "", cell: (r) => r.status === "pending" ? (
            <div className="flex gap-1">
              <ConfirmAction description={t("lifecycle.approve_confirm")} onConfirm={() => decide.mutate({ id: r.id, approve: true })}>
                <Button size="sm" variant="outline" disabled={decide.isPending}>{t("lifecycle.approve")}</Button>
              </ConfirmAction>
              <Button size="sm" variant="ghost" disabled={decide.isPending} onClick={() => decide.mutate({ id: r.id, approve: false })}>{t("lifecycle.reject")}</Button>
            </div>
          ) : null },
        ]}
      />
      <CancellationReasonsAdminCard />
    </div>
  );
}

function CancellationReasonsAdminCard() {
  const { t, tCode } = useI18n();
  const qc = useQueryClient();
  const q = useQuery({
    queryKey: ["admin", "cancellation-reasons"],
    queryFn: () => api<{ items: CancellationReason[] }>("/admin/cancellation-reasons"),
  });
  const [label, setLabel] = useState("");
  const [requiresNote, setRequiresNote] = useState(false);
  const done = () => void qc.invalidateQueries({ queryKey: ["admin", "cancellation-reasons"] });
  const fail = (e: unknown) => toast.error(e instanceof ApiError ? tCode(e.code) : t("error.internal"));
  const add = useMutation({
    mutationFn: () => api("/admin/cancellation-reasons", { method: "POST", body: { label, requires_note: requiresNote } }),
    onSuccess: () => { setLabel(""); setRequiresNote(false); done(); },
    onError: fail,
  });
  const patch = useMutation({
    mutationFn: (x: { id: string; enabled?: boolean }) => api(`/admin/cancellation-reasons/${x.id}`, { method: "PATCH", body: { enabled: x.enabled } }),
    onSuccess: done,
    onError: fail,
  });
  const del = useMutation({
    mutationFn: (id: string) => api(`/admin/cancellation-reasons/${id}`, { method: "DELETE" }),
    onSuccess: done,
    onError: fail,
  });
  return (
    <Card>
      <CardHeader>
        <CardTitle>{t("lifecycle.cancel_reasons_admin")}</CardTitle>
        <CardDescription>{t("lifecycle.cancel_reasons_admin_hint")}</CardDescription>
      </CardHeader>
      <CardContent className="flex flex-col gap-3">
        <form className="flex flex-col gap-3 sm:flex-row sm:items-end" onSubmit={(e) => { e.preventDefault(); add.mutate(); }}>
          <div className="flex flex-1 flex-col gap-2">
            <Label htmlFor="cr-label">{t("lifecycle.cancel_reason_label")}</Label>
            <Input id="cr-label" value={label} maxLength={200} onChange={(e) => setLabel(e.target.value)} placeholder={t("lifecycle.cancel_reason_new")} />
          </div>
          <label className="flex items-center gap-2 text-sm">
            <Checkbox checked={requiresNote} onCheckedChange={(v) => setRequiresNote(v === true)} />
            {t("lifecycle.cancel_reason_requires_note")}
          </label>
          <Button type="submit" className="min-h-11 sm:min-h-9" disabled={!label.trim() || add.isPending}>{t("common.add")}</Button>
        </form>
        <ul className="flex flex-col divide-y rounded-md border">
          {(q.data?.items ?? []).length === 0 && <li className="p-3 text-sm text-muted-foreground">{t("lifecycle.cancel_reasons_none")}</li>}
          {q.data?.items.map((x) => (
            <li key={x.id} className="flex flex-wrap items-center justify-between gap-2 p-3 text-sm">
              <span className="break-words">
                {x.label}
                {x.requires_note ? <span className="text-muted-foreground"> · {t("lifecycle.cancel_reason_requires_note")}</span> : null}
                {x.enabled === false ? <Badge variant="secondary" className="ml-2">{t("lifecycle.cancel_reason_inactive")}</Badge> : null}
              </span>
              <div className="flex gap-1">
                <Button size="sm" variant="outline" disabled={patch.isPending} onClick={() => patch.mutate({ id: x.id, enabled: x.enabled === false })}>
                  {x.enabled !== false ? t("admin.plugins.disable") : t("admin.plugins.enable")}
                </Button>
                <ConfirmAction description={t("lifecycle.cancel_reason_delete")} onConfirm={() => del.mutate(x.id)}>
                  <Button size="sm" variant="ghost" aria-label={t("common.delete")}><TrashIcon aria-hidden /></Button>
                </ConfirmAction>
              </div>
            </li>
          ))}
        </ul>
      </CardContent>
    </Card>
  );
}
import { ArrowDownIcon, ArrowUpIcon, PencilSimpleIcon, TrashIcon, XCircleIcon } from "@phosphor-icons/react";
import { Dialog, DialogContent, DialogFooter, DialogHeader, DialogTitle } from "@/components/ui/dialog";
  const [edit, setEdit] = useState<CancellationReason | null>(null);
  const [editLabel, setEditLabel] = useState("");
  const [editRequiresNote, setEditRequiresNote] = useState(false);
  const items = q.data?.items ?? [];
    mutationFn: (x: { id: string; enabled?: boolean; label?: string; requires_note?: boolean }) =>
      api(`/admin/cancellation-reasons/${x.id}`, {
        method: "PATCH",
        body: {
          ...(x.enabled !== undefined ? { enabled: x.enabled } : {}),
          ...(x.label !== undefined ? { label: x.label } : {}),
          ...(x.requires_note !== undefined ? { requires_note: x.requires_note } : {}),
        },
      }),
    onSuccess: () => { setEdit(null); done(); },
  const move = useMutation({
    mutationFn: (x: { id: string; delta: number }) =>
      api(`/admin/cancellation-reasons/${x.id}/move`, { method: "POST", body: { delta: x.delta } }),
  const openEdit = (x: CancellationReason) => {
    setEdit(x);
    setEditLabel(x.label);
    setEditRequiresNote(x.requires_note);
  };
          {items.length === 0 && <li className="p-3 text-sm text-muted-foreground">{t("lifecycle.cancel_reasons_none")}</li>}
          {items.map((x, i) => (
                <Button size="sm" variant="ghost" aria-label={t("ops.up")} disabled={i === 0 || move.isPending} onClick={() => move.mutate({ id: x.id, delta: -1 })}>
                  <ArrowUpIcon aria-hidden />
                <Button size="sm" variant="ghost" aria-label={t("ops.down")} disabled={i >= items.length - 1 || move.isPending} onClick={() => move.mutate({ id: x.id, delta: 1 })}>
                  <ArrowDownIcon aria-hidden />
                <Button size="sm" variant="ghost" aria-label={t("common.edit")} onClick={() => openEdit(x)}>
                  <PencilSimpleIcon aria-hidden />
      <Dialog open={edit !== null} onOpenChange={(o) => { if (!o) setEdit(null); }}>
        <DialogContent className="sm:max-w-md">
          <DialogHeader><DialogTitle>{t("common.edit")}</DialogTitle></DialogHeader>
          <div className="flex flex-col gap-3">
            <div className="grid gap-2">
              <Label htmlFor="cr-edit-label">{t("lifecycle.cancel_reason_label")}</Label>
              <Input id="cr-edit-label" value={editLabel} maxLength={200} onChange={(e) => setEditLabel(e.target.value)} />
            <label className="flex items-center gap-2 text-sm">
              <Checkbox checked={editRequiresNote} onCheckedChange={(v) => setEditRequiresNote(v === true)} />
              {t("lifecycle.cancel_reason_requires_note")}
            </label>
          <DialogFooter>
            <Button
              disabled={!editLabel.trim() || patch.isPending}
              onClick={() => edit && patch.mutate({ id: edit.id, label: editLabel, requires_note: editRequiresNote })}
            >
              {t("common.save")}
            </Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>
