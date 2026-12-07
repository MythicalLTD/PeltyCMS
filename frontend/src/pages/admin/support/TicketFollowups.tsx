import { useState } from "react";
import { Link } from "react-router";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { CheckIcon, ClockCountdownIcon, PlusIcon, TrashIcon } from "@phosphor-icons/react";
import { toast } from "sonner";
import { PageHeader } from "@/components/PageHeader";
import { EmptyState } from "@/components/EmptyState";
import { ConfirmAction } from "@/components/ConfirmAction";
import { FormError } from "@/components/Field";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "@/components/ui/card";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import { Skeleton } from "@/components/ui/skeleton";
import { Textarea } from "@/components/ui/textarea";
import { api, ApiError } from "@/lib/api";
import { formatDateTime } from "@/lib/format";
import { useI18n } from "@/lib/i18n";
import { fromLocalInput, toLocalInput } from "@/lib/sales";
import type { Staff } from "@/lib/support/support";

interface Followup {
  id: string;
  ticket_id: string;
  ticket_number: number;
  ticket_subject: string;
  customer_id: string | null;
  customer_email: string | null;
  due_at: string;
  assigned_to: string | null;
  assigned_email: string | null;
  notes: string;
  status: string;
}

const STATUSES = ["pending", "done", "cancelled"] as const;

function useErr() {
  const { t, tCode } = useI18n();
  const [error, setError] = useState<string | null>(null);
  const onError = (e: unknown) => setError(e instanceof ApiError ? tCode(e.code) : t("error.internal"));
  return { error, setError, onError };
}

/** Sidebar card: schedule and complete follow-ups on one ticket. */
export function TicketFollowupsCard({ ticketId }: { ticketId: string }) {
  const { t, tCode, lang } = useI18n();
  const qc = useQueryClient();
  const key = ["admin", "ticket-followups", ticketId];
  const { data } = useQuery({
    queryKey: key,
    queryFn: () => api<{ items: Followup[] }>(`/admin/tickets/${ticketId}/followups`),
  });
  const { data: staff } = useQuery({
    queryKey: ["admin", "ticket-staff"],
    queryFn: () => api<{ items: Staff[] }>("/admin/ticket-staff"),
  });
  const refresh = () => {
    void qc.invalidateQueries({ queryKey: key });
    void qc.invalidateQueries({ queryKey: ["admin", "ticket-followups"] });
  };
  const [due, setDue] = useState("");
  const [notes, setNotes] = useState("");
  const [assignee, setAssignee] = useState("none");
  const { error, setError, onError } = useErr();
  const add = useMutation({
    mutationFn: () =>
      api(`/admin/tickets/${ticketId}/followups`, {
        method: "POST",
        body: {
          due_at: fromLocalInput(due),
          notes,
          assigned_to: assignee === "none" ? null : assignee,
        },
      }),
    onSuccess: () => {
      setDue("");
      setNotes("");
      setAssignee("none");
      setError(null);
      refresh();
      toast.success(t("common.saved"));
    },
    onError,
  });
  const save = useMutation({
    mutationFn: (x: Followup) =>
      api(`/admin/ticket-followups/${x.id}`, {
        method: "PUT",
        body: {
          due_at: x.due_at,
          notes: x.notes,
          assigned_to: x.assigned_to,
          status: x.status,
        },
      }),
    onSuccess: () => {
      setError(null);
      refresh();
    },
    onError,
  });
  const del = useMutation({
    mutationFn: (id: string) => api(`/admin/ticket-followups/${id}`, { method: "DELETE" }),
    onSuccess: refresh,
    onError,
  });
  const [now] = useState(() => Date.now());
  const pending = (data?.items ?? []).filter((x) => x.status === "pending");
  const done = (data?.items ?? []).filter((x) => x.status !== "pending");
  return (
    <Card>
      <CardHeader>
        <CardTitle>{t("ticket_followups.card_title")}</CardTitle>
        <CardDescription>{t("ticket_followups.card_hint")}</CardDescription>
      </CardHeader>
      <CardContent className="flex flex-col gap-3">
        <form
          className="grid gap-2"
          onSubmit={(e) => {
            e.preventDefault();
            add.mutate();
          }}
        >
          <div className="grid gap-2">
            <Label htmlFor={`fu-due-${ticketId}`}>{t("ticket_followups.due_at")}</Label>
            <Input
              id={`fu-due-${ticketId}`}
              type="datetime-local"
              required
              value={due}
              onChange={(e) => setDue(e.target.value)}
            />
          </div>
          <div className="grid gap-2">
            <Label>{t("ticket_followups.assignee")}</Label>
            <Select value={assignee} onValueChange={setAssignee}>
              <SelectTrigger className="w-full">
                <SelectValue />
              </SelectTrigger>
              <SelectContent>
                <SelectItem value="none">{t("ticket_followups.any_staff")}</SelectItem>
                {(staff?.items ?? []).map((u) => (
                  <SelectItem key={u.id} value={u.id}>
                    {u.display_name || u.email}
                  </SelectItem>
                ))}
              </SelectContent>
            </Select>
          </div>
          <Textarea
            rows={2}
            maxLength={5000}
            value={notes}
            onChange={(e) => setNotes(e.target.value)}
            placeholder={t("ticket_followups.notes_placeholder")}
            aria-label={t("ticket_followups.notes")}
          />
          <Button type="submit" size="sm" disabled={!due || add.isPending}>
            <PlusIcon aria-hidden />
            {t("ticket_followups.add")}
          </Button>
        </form>
        <FormError message={error} />
        <ul className="flex flex-col gap-2 text-sm">
          {pending.map((x) => {
            const overdue = new Date(x.due_at).getTime() < now;
            return (
              <li key={x.id} className="flex flex-col gap-2 rounded-md border p-2">
                <div className="flex items-start justify-between gap-2">
                  <div className="min-w-0">
                    <p className="font-medium">
                      {formatDateTime(x.due_at, lang)}
                      {overdue && (
                        <Badge variant="destructive" className="ml-2">
                          {t("ticket_followups.overdue")}
                        </Badge>
                      )}
                    </p>
                    <p className="truncate text-xs text-muted-foreground">
                      {x.assigned_email ?? t("ticket_followups.any_staff")}
                      {x.notes ? ` · ${x.notes}` : ""}
                    </p>
                  </div>
                  <div className="flex shrink-0 gap-1">
                    <Button
                      size="icon"
                      variant="ghost"
                      aria-label={t("ticket_followups.mark_done")}
                      disabled={save.isPending}
                      onClick={() => save.mutate({ ...x, status: "done" })}
                    >
                      <CheckIcon aria-hidden />
                    </Button>
                    <ConfirmAction description={t("ticket_followups.delete_confirm")} onConfirm={() => del.mutate(x.id)}>
                      <Button size="icon" variant="ghost" aria-label={t("common.delete")}>
                        <TrashIcon aria-hidden />
                      </Button>
                    </ConfirmAction>
                  </div>
                </div>
              </li>
            );
          })}
          {done.slice(0, 3).map((x) => (
            <li key={x.id} className="text-xs text-muted-foreground">
              {tCode(`ticket_followups.status.${x.status}`)} · {formatDateTime(x.due_at, lang)}
              {x.notes ? ` · ${x.notes}` : ""}
            </li>
          ))}
        </ul>
      </CardContent>
    </Card>
  );
}

/** Staff list of ticket follow-up reminders (due / overdue / mine). */
export function AdminTicketFollowupsPage() {
  const { t, tCode } = useI18n();
  const qc = useQueryClient();
  const [now] = useState(() => Date.now());
  const [filter, setFilter] = useState<"open" | "overdue" | "mine" | "done">("open");
  const qs =
    filter === "overdue"
      ? "overdue=true"
      : filter === "mine"
        ? "status=open&mine=true"
        : filter === "done"
          ? "status=done"
          : "status=open";
  const q = useQuery({
    queryKey: ["admin", "ticket-followups", filter],
    queryFn: () => api<{ items: Followup[] }>(`/admin/ticket-followups?${qs}`),
  });
  const { data: staff } = useQuery({
    queryKey: ["admin", "ticket-staff"],
    queryFn: () => api<{ items: Staff[] }>("/admin/ticket-staff"),
  });
  const fail = (e: unknown) => toast.error(e instanceof ApiError ? tCode(e.code) : t("error.internal"));
  const refresh = () => void qc.invalidateQueries({ queryKey: ["admin", "ticket-followups"] });
  const save = useMutation({
    mutationFn: (x: Followup) =>
      api(`/admin/ticket-followups/${x.id}`, {
        method: "PUT",
        body: {
          due_at: x.due_at.includes("T") && x.due_at.length === 16 ? fromLocalInput(x.due_at) : x.due_at,
          notes: x.notes,
          assigned_to: x.assigned_to,
          status: x.status,
        },
      }),
    onSuccess: () => {
      refresh();
      toast.success(t("common.saved"));
    },
    onError: fail,
  });
  const del = useMutation({
    mutationFn: (id: string) => api(`/admin/ticket-followups/${id}`, { method: "DELETE" }),
    onSuccess: refresh,
    onError: fail,
  });
  return (
    <div className="flex flex-col gap-6">
      <PageHeader title={t("ticket_followups.title")} description={t("ticket_followups.subtitle")} />
      <div className="flex flex-wrap gap-2">
        {(
          [
            ["open", "ticket_followups.filter_open"],
            ["overdue", "ticket_followups.filter_overdue"],
            ["mine", "ticket_followups.filter_mine"],
            ["done", "ticket_followups.filter_done"],
          ] as const
        ).map(([id, label]) => (
          <Button key={id} size="sm" variant={filter === id ? "default" : "outline"} onClick={() => setFilter(id)}>
            {t(label)}
          </Button>
        ))}
      </div>
      {!q.data ? (
        <Skeleton className="h-24 w-full" />
      ) : q.data.items.length === 0 ? (
        <EmptyState icon={ClockCountdownIcon} title={t("ticket_followups.empty")} />
      ) : (
        <ul className="grid gap-2">
          {q.data.items.map((x) => {
            const overdue = x.status === "pending" && new Date(x.due_at).getTime() < now;
            return (
              <li key={x.id} className="flex flex-col gap-3 rounded-md border bg-card p-3 lg:flex-row lg:items-start">
                <div className="grid min-w-0 flex-1 gap-2 sm:grid-cols-2 lg:grid-cols-4">
                  <div className="flex min-w-0 flex-col gap-1">
                    <Link className="truncate font-medium hover:underline" to={`/admin/tickets/${x.ticket_id}`}>
                      #{x.ticket_number} {x.ticket_subject}
                    </Link>
                    <span className="text-xs text-muted-foreground">
                      {x.customer_email ?? t("ticket_followups.no_client")}
                      {overdue ? ` · ${t("ticket_followups.overdue")}` : ""}
                    </span>
                  </div>
                  <Input
                    aria-label={t("ticket_followups.due_at")}
                    type="datetime-local"
                    value={toLocalInput(x.due_at)}
                    onChange={(e) => save.mutate({ ...x, due_at: e.target.value })}
                  />
                  <Select
                    value={x.assigned_to ?? "none"}
                    onValueChange={(v) => save.mutate({ ...x, assigned_to: v === "none" ? null : v })}
                  >
                    <SelectTrigger className="w-full" aria-label={t("ticket_followups.assignee")}>
                      <SelectValue />
                    </SelectTrigger>
                    <SelectContent>
                      <SelectItem value="none">{t("ticket_followups.any_staff")}</SelectItem>
                      {(staff?.items ?? []).map((u) => (
                        <SelectItem key={u.id} value={u.id}>
                          {u.display_name || u.email}
                        </SelectItem>
                      ))}
                    </SelectContent>
                  </Select>
                  <Select value={x.status} onValueChange={(v) => save.mutate({ ...x, status: v })}>
                    <SelectTrigger className="w-full" aria-label={t("billing.status")}>
                      <SelectValue />
                    </SelectTrigger>
                    <SelectContent>
                      {STATUSES.map((s) => (
                        <SelectItem key={s} value={s}>
                          {tCode(`ticket_followups.status.${s}`)}
                        </SelectItem>
                      ))}
                    </SelectContent>
                  </Select>
                  <Textarea
                    className="sm:col-span-2 lg:col-span-4"
                    aria-label={t("ticket_followups.notes")}
                    rows={2}
                    maxLength={5000}
                    value={x.notes}
                    onBlur={(e) => {
                      if (e.target.value !== x.notes) save.mutate({ ...x, notes: e.target.value });
                    }}
                    onChange={(e) => {
                      const items = q.data?.items.map((row) => (row.id === x.id ? { ...row, notes: e.target.value } : row));
                      if (items) qc.setQueryData(["admin", "ticket-followups", filter], { items });
                    }}
                  />
                </div>
                <ConfirmAction description={t("ticket_followups.delete_confirm")} onConfirm={() => del.mutate(x.id)}>
                  <Button size="icon" variant="ghost" aria-label={t("common.delete")}>
                    <TrashIcon aria-hidden />
                  </Button>
                </ConfirmAction>
              </li>
            );
          })}
        </ul>
      )}
    </div>
  );
}
