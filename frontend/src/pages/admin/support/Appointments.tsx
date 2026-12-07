import { useState } from "react";
import { Link } from "react-router";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { CalendarDotsIcon, PlusIcon, TrashIcon } from "@phosphor-icons/react";
import { toast } from "sonner";
import { PageHeader } from "@/components/PageHeader";
import { EmptyState } from "@/components/EmptyState";
import { ConfirmAction } from "@/components/ConfirmAction";
import { CustomerPicker } from "@/components/admin/CustomerPicker";
import { Button } from "@/components/ui/button";
import { Card, CardContent, CardHeader, CardTitle } from "@/components/ui/card";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { Skeleton } from "@/components/ui/skeleton";
import { Textarea } from "@/components/ui/textarea";
import { api, ApiError } from "@/lib/api";
import { formatDate } from "@/lib/format";
import { useI18n } from "@/lib/i18n";

interface Appointment {
  id: string;
  scheduled_on: string;
  customer_id: string;
  customer_email: string | null;
  ticket_id: string | null;
  ticket_number: number | null;
  notes: string;
}

export function AdminAppointmentsPage() {
  const { t, tCode, lang } = useI18n();
  const qc = useQueryClient();
  const q = useQuery({
    queryKey: ["admin", "appointments"],
    queryFn: () => api<{ items: Appointment[] }>("/admin/appointments"),
  });
  const [date, setDate] = useState("");
  const [customer, setCustomer] = useState("");
  const [ticket, setTicket] = useState("");
  const [notes, setNotes] = useState("");
  const fail = (e: unknown) => toast.error(e instanceof ApiError ? tCode(e.code) : t("error.internal"));
  const refresh = () => {
    void qc.invalidateQueries({ queryKey: ["admin", "appointments"] });
    void qc.invalidateQueries({ queryKey: ["admin", "calendar"] });
  };
  const add = useMutation({
    mutationFn: () =>
      api("/admin/appointments", {
        method: "POST",
        body: {
          scheduled_on: date,
          customer_id: customer,
          ticket_id: ticket.trim() || null,
          notes,
        },
      }),
    onSuccess: () => {
      setDate("");
      setCustomer("");
      setTicket("");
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
        body: {
          scheduled_on: x.scheduled_on,
          customer_id: x.customer_id,
          ticket_id: x.ticket_id,
          notes: x.notes,
        },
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
  return (
    <div className="flex flex-col gap-6">
      <PageHeader title={t("appointments.title")} description={t("appointments.subtitle")} />
      <Card>
        <CardHeader>
          <CardTitle>{t("appointments.new")}</CardTitle>
        </CardHeader>
        <CardContent>
          <form
            className="grid gap-4 md:grid-cols-2 xl:grid-cols-[1fr_2fr_2fr_2fr_auto] xl:items-end"
            onSubmit={(e) => {
              e.preventDefault();
              add.mutate();
            }}
          >
            <div className="flex flex-col gap-2">
              <Label htmlFor="appt-date">{t("appointments.date")}</Label>
              <Input id="appt-date" type="date" required value={date} onChange={(e) => setDate(e.target.value)} />
            </div>
            <div className="flex flex-col gap-2">
              <Label>{t("appointments.client")}</Label>
              <CustomerPicker value={customer} onChange={setCustomer} />
            </div>
            <div className="flex flex-col gap-2">
              <Label htmlFor="appt-ticket">{t("appointments.ticket")}</Label>
              <Input
                id="appt-ticket"
                value={ticket}
                onChange={(e) => setTicket(e.target.value)}
                placeholder={t("appointments.ticket_placeholder")}
              />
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
            <Button type="submit" disabled={add.isPending || !date || !customer} className="min-h-11 xl:min-h-9">
              <PlusIcon data-icon="inline-start" aria-hidden />
              {t("appointments.add")}
            </Button>
          </form>
        </CardContent>
      </Card>
      {!q.data ? (
        <Skeleton className="h-24 w-full" />
      ) : q.data.items.length === 0 ? (
        <EmptyState icon={CalendarDotsIcon} title={t("appointments.empty")} />
      ) : (
        <ul className="grid gap-2">
          {q.data.items.map((x) => (
            <li key={x.id} className="flex flex-col gap-3 rounded-md border bg-card p-3 sm:flex-row sm:items-start">
              <div className="grid min-w-0 flex-1 gap-2 sm:grid-cols-2 lg:grid-cols-4">
                <Input
                  aria-label={t("appointments.date")}
                  type="date"
                  value={x.scheduled_on}
                  onChange={(e) => save.mutate({ ...x, scheduled_on: e.target.value })}
                />
                <div className="flex min-w-0 flex-col justify-center text-sm">
                  <Link className="truncate hover:underline" to={`/admin/customers/${x.customer_id}`}>
                    {x.customer_email ?? x.customer_id}
                  </Link>
                  <span className="text-xs text-muted-foreground">{formatDate(x.scheduled_on, lang)}</span>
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
                    if (items) qc.setQueryData(["admin", "appointments"], { items });
                  }}
                />
              </div>
              <ConfirmAction description={t("appointments.delete_confirm")} onConfirm={() => del.mutate(x.id)}>
                <Button size="icon" variant="ghost" aria-label={t("common.delete")}>
                  <TrashIcon aria-hidden />
                </Button>
              </ConfirmAction>
            </li>
          ))}
        </ul>
      )}
    </div>
  );
}
