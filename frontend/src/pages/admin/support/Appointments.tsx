import { useMemo, useState } from "react";
import { Link } from "react-router";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { CalendarDotsIcon, CheckIcon, PlusIcon, TrashIcon, XIcon } from "@phosphor-icons/react";
import { toast } from "sonner";
import { PageHeader } from "@/components/PageHeader";
import { EmptyState } from "@/components/EmptyState";
import { ConfirmAction } from "@/components/ConfirmAction";
import { CustomerPicker } from "@/components/admin/CustomerPicker";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Card, CardContent, CardHeader, CardTitle } from "@/components/ui/card";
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
import { appointmentRange, type AppointmentRange } from "./appointmentsRange";

interface Appointment {
  id: string;
  scheduled_on: string;
  starts_at: string;
  customer_id: string;
  customer_email: string | null;
  ticket_id: string | null;
  ticket_number: number | null;
  assigned_to: string | null;
  assigned_email: string | null;
  notes: string;
  status: string;
}

export function AdminAppointmentsPage() {
  const { t, tCode, lang } = useI18n();
  const qc = useQueryClient();
  const [range, setRange] = useState<AppointmentRange>("upcoming");
  const [status, setStatus] = useState("scheduled");
  const [assigneeFilter, setAssigneeFilter] = useState("all");
  const window = useMemo(() => appointmentRange(range, new Date()), [range]);
  const qs = new URLSearchParams();
  if (window.from) qs.set("from", window.from);
  if (window.to) qs.set("to", window.to);
  qs.set("status", status);
  if (assigneeFilter !== "all") qs.set("assigned_to", assigneeFilter);
  const q = useQuery({
    queryKey: ["admin", "appointments", range, status, assigneeFilter],
    queryFn: () => api<{ items: Appointment[] }>(`/admin/appointments?${qs}`),
  });
  const { data: staff } = useQuery({
    queryKey: ["admin", "ticket-staff"],
    queryFn: () => api<{ items: Staff[] }>("/admin/ticket-staff"),
  });
  const [starts, setStarts] = useState("");
  const [customer, setCustomer] = useState("");
  const [ticket, setTicket] = useState("");
  const [assignee, setAssignee] = useState("none");
  const [notes, setNotes] = useState("");
  const fail = (e: unknown) => toast.error(e instanceof ApiError ? tCode(e.code) : t("error.internal"));
  const refresh = () => {
    void qc.invalidateQueries({ queryKey: ["admin", "appointments"] });
    void qc.invalidateQueries({ queryKey: ["admin", "calendar"] });
  };
  const bodyOf = (x: {
    starts_at: string;
    customer_id: string;
    ticket_number?: string;
    ticket_id?: string | null;
    assigned_to: string | null;
    notes: string;
    status: string;
  }) => {
    const ticketNum = x.ticket_number?.trim();
    const n = ticketNum && /^\d+$/.test(ticketNum) ? Number(ticketNum) : null;
    return {
      starts_at: fromLocalInput(x.starts_at),
      customer_id: x.customer_id,
      ticket_id: n != null ? null : x.ticket_id ?? null,
      ticket_number: n,
      assigned_to: x.assigned_to,
      notes: x.notes,
      status: x.status,
    };
  };
  const add = useMutation({
    mutationFn: () =>
      api("/admin/appointments", {
        method: "POST",
        body: bodyOf({
          starts_at: starts,
          customer_id: customer,
          ticket_number: ticket,
          assigned_to: assignee === "none" ? null : assignee,
          notes,
          status: "scheduled",
        }),
      }),
    onSuccess: () => {
      setStarts("");
      setCustomer("");
      setTicket("");
      setAssignee("none");
      setNotes("");
      refresh();
      toast.success(t("common.saved"));
    },
    onError: fail,
  });
  const save = useMutation({
    mutationFn: (x: Appointment) =>
      api(`/admin/appointments/${x.id}`, {
        method: "PUT",
        body: bodyOf({
          starts_at: toLocalInput(x.starts_at),
          customer_id: x.customer_id,
          ticket_id: x.ticket_id,
          assigned_to: x.assigned_to,
          notes: x.notes,
          status: x.status,
        }),
      }),
    onSuccess: () => {
      refresh();
      toast.success(t("common.saved"));
    },
    onError: fail,
  });
  const del = useMutation({
    mutationFn: (id: string) => api(`/admin/appointments/${id}`, { method: "DELETE" }),
    onSuccess: refresh,
    onError: fail,
  });
  const patchStatus = (x: Appointment, next: string) => save.mutate({ ...x, status: next });
  return (
    <div className="flex flex-col gap-6">
      <PageHeader title={t("appointments.title")} description={t("appointments.subtitle")} />
      <Card>
        <CardHeader>
          <CardTitle>{t("appointments.new")}</CardTitle>
        </CardHeader>
        <CardContent>
          <form
            className="grid gap-4 md:grid-cols-2 xl:grid-cols-[1.4fr_2fr_1fr_1.4fr_2fr_auto] xl:items-end"
            onSubmit={(e) => {
              e.preventDefault();
              add.mutate();
            }}
          >
            <div className="flex flex-col gap-2">
              <Label htmlFor="appt-starts">{t("appointments.starts")}</Label>
              <Input
                id="appt-starts"
                type="datetime-local"
                required
                value={starts}
                onChange={(e) => setStarts(e.target.value)}
              />
            </div>
            <div className="flex flex-col gap-2">
              <Label>{t("appointments.client")}</Label>
              <CustomerPicker value={customer} onChange={setCustomer} />
            </div>
            <div className="flex flex-col gap-2">
              <Label htmlFor="appt-ticket">{t("appointments.ticket")}</Label>
              <Input
                id="appt-ticket"
                inputMode="numeric"
                value={ticket}
                onChange={(e) => setTicket(e.target.value)}
                placeholder={t("appointments.ticket_placeholder")}
              />
            </div>
            <div className="flex flex-col gap-2">
              <Label>{t("appointments.assignee")}</Label>
              <Select value={assignee} onValueChange={setAssignee}>
                <SelectTrigger>
                  <SelectValue placeholder={t("appointments.assignee_none")} />
                </SelectTrigger>
                <SelectContent>
                  <SelectItem value="none">{t("appointments.assignee_none")}</SelectItem>
                  {(staff?.items ?? []).map((s) => (
                    <SelectItem key={s.id} value={s.id}>
                      {s.display_name || s.email}
                    </SelectItem>
                  ))}
                </SelectContent>
              </Select>
            </div>
            <div className="flex flex-col gap-2">
              <Label htmlFor="appt-notes">{t("appointments.notes")}</Label>
              <Textarea
                id="appt-notes"
                rows={2}
                maxLength={5000}
                value={notes}
                onChange={(e) => setNotes(e.target.value)}
                placeholder={t("appointments.notes_placeholder")}
              />
            </div>
            <Button type="submit" disabled={add.isPending || !starts || !customer} className="min-h-11 xl:min-h-9">
              <PlusIcon data-icon="inline-start" aria-hidden />
              {t("appointments.add")}
            </Button>
          </form>
        </CardContent>
      </Card>
      <div className="flex flex-wrap gap-3">
        <Select value={range} onValueChange={(v) => setRange(v as AppointmentRange)}>
          <SelectTrigger className="w-[11rem]" aria-label={t("appointments.range")}>
            <SelectValue />
          </SelectTrigger>
          <SelectContent>
            <SelectItem value="upcoming">{t("appointments.range_upcoming")}</SelectItem>
            <SelectItem value="today">{t("appointments.range_today")}</SelectItem>
            <SelectItem value="week">{t("appointments.range_week")}</SelectItem>
            <SelectItem value="all">{t("appointments.range_all")}</SelectItem>
          </SelectContent>
        </Select>
        <Select value={status} onValueChange={setStatus}>
          <SelectTrigger className="w-[11rem]" aria-label={t("appointments.status")}>
            <SelectValue />
          </SelectTrigger>
          <SelectContent>
            <SelectItem value="scheduled">{t("appointments.status_scheduled")}</SelectItem>
            <SelectItem value="completed">{t("appointments.status_completed")}</SelectItem>
            <SelectItem value="cancelled">{t("appointments.status_cancelled")}</SelectItem>
            <SelectItem value="all">{t("appointments.status_all")}</SelectItem>
          </SelectContent>
        </Select>
        <Select value={assigneeFilter} onValueChange={setAssigneeFilter}>
          <SelectTrigger className="w-[14rem]" aria-label={t("appointments.assignee")}>
            <SelectValue />
          </SelectTrigger>
          <SelectContent>
            <SelectItem value="all">{t("appointments.assignee_any")}</SelectItem>
            {(staff?.items ?? []).map((s) => (
              <SelectItem key={s.id} value={s.id}>
                {s.display_name || s.email}
              </SelectItem>
            ))}
          </SelectContent>
        </Select>
      </div>
      {!q.data ? (
        <Skeleton className="h-24 w-full" />
      ) : q.data.items.length === 0 ? (
        <EmptyState icon={CalendarDotsIcon} title={t("appointments.empty")} />
      ) : (
        <ul className="grid gap-2">
          {q.data.items.map((x) => {
            const overdue = x.status === "scheduled" && new Date(x.starts_at).getTime() < Date.now();
            return (
              <li key={x.id} className="flex flex-col gap-3 rounded-md border bg-card p-3 sm:flex-row sm:items-start">
                <div className="grid min-w-0 flex-1 gap-2 sm:grid-cols-2 lg:grid-cols-5">
                  <div className="flex flex-col gap-1">
                    <Input
                      aria-label={t("appointments.starts")}
                      type="datetime-local"
                      value={toLocalInput(x.starts_at)}
                      onChange={(e) => {
                        const items = q.data?.items.map((row) =>
                          row.id === x.id ? { ...row, starts_at: fromLocalInput(e.target.value) } : row,
                        );
                        if (items) qc.setQueryData(["admin", "appointments", range, status, assigneeFilter], { items });
                      }}
                      onBlur={(e) => {
                        if (fromLocalInput(e.target.value) !== x.starts_at) {
                          save.mutate({ ...x, starts_at: fromLocalInput(e.target.value) });
                        }
                      }}
                    />
                    <span className="text-xs text-muted-foreground">{formatDateTime(x.starts_at, lang)}</span>
                  </div>
                  <div className="flex min-w-0 flex-col justify-center gap-1 text-sm">
                    <Link className="truncate hover:underline" to={`/admin/customers/${x.customer_id}`}>
                      {x.customer_email ?? x.customer_id}
                    </Link>
                    {overdue ? <Badge variant="destructive">{t("appointments.overdue")}</Badge> : null}
                  </div>
                  <div className="flex min-w-0 flex-col justify-center text-sm">
                    {x.ticket_id ? (
                      <Link className="truncate hover:underline" to={`/admin/tickets/${x.ticket_id}`}>
                        {x.ticket_number != null ? `#${x.ticket_number}` : x.ticket_id}
                      </Link>
                    ) : (
                      <span className="text-muted-foreground">{t("appointments.no_ticket")}</span>
                    )}
                  </div>
                  <Select
                    value={x.assigned_to ?? "none"}
                    onValueChange={(v) => save.mutate({ ...x, assigned_to: v === "none" ? null : v })}
                  >
                    <SelectTrigger aria-label={t("appointments.assignee")}>
                      <SelectValue />
                    </SelectTrigger>
                    <SelectContent>
                      <SelectItem value="none">{t("appointments.assignee_none")}</SelectItem>
                      {(staff?.items ?? []).map((s) => (
                        <SelectItem key={s.id} value={s.id}>
                          {s.display_name || s.email}
                        </SelectItem>
                      ))}
                    </SelectContent>
                  </Select>
                  <Textarea
                    aria-label={t("appointments.notes")}
                    rows={2}
                    maxLength={5000}
                    value={x.notes}
                    onBlur={(e) => {
                      if (e.target.value !== x.notes) save.mutate({ ...x, notes: e.target.value });
                    }}
                    onChange={(e) => {
                      const items = q.data?.items.map((row) => (row.id === x.id ? { ...row, notes: e.target.value } : row));
                      if (items) qc.setQueryData(["admin", "appointments", range, status, assigneeFilter], { items });
                    }}
                  />
                </div>
                <div className="flex shrink-0 items-center gap-1">
                  <Badge variant={x.status === "scheduled" ? "secondary" : "outline"}>
                    {x.status === "completed"
                      ? t("appointments.status_completed")
                      : x.status === "cancelled"
                        ? t("appointments.status_cancelled")
                        : t("appointments.status_scheduled")}
                  </Badge>
                  {x.status === "scheduled" ? (
                    <>
                      <Button
                        size="icon"
                        variant="ghost"
                        aria-label={t("appointments.mark_done")}
                        onClick={() => patchStatus(x, "completed")}
                      >
                        <CheckIcon aria-hidden />
                      </Button>
                      <Button
                        size="icon"
                        variant="ghost"
                        aria-label={t("appointments.mark_cancelled")}
                        onClick={() => patchStatus(x, "cancelled")}
                      >
                        <XIcon aria-hidden />
                      </Button>
                    </>
                  ) : null}
                  <ConfirmAction description={t("appointments.delete_confirm")} onConfirm={() => del.mutate(x.id)}>
                    <Button size="icon" variant="ghost" aria-label={t("common.delete")}>
                      <TrashIcon aria-hidden />
                    </Button>
                  </ConfirmAction>
                </div>
              </li>
            );
          })}
        </ul>
      )}
    </div>
  );
}
