import { ArrowClockwiseIcon, EnvelopeSimpleIcon, FunnelXIcon } from "@phosphor-icons/react";
import { useEffect, useState } from "react";
import { useMutation, useQuery } from "@tanstack/react-query";
import { toast } from "sonner";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Dialog, DialogContent, DialogHeader, DialogTitle } from "@/components/ui/dialog";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { NativeSelect } from "@/components/ui/native-select";
import { Skeleton } from "@/components/ui/skeleton";
import { PageHeader } from "@/components/PageHeader";
import { ListCard } from "@/components/ListPage";
import { api, ApiError } from "@/lib/api";
import { formatDateTime } from "@/lib/format";
import { useI18n } from "@/lib/i18n";

export interface EmailLogEntry {
  id: string;
  user_id: string | null;
  recipient: string;
  template: string;
  locale: string;
  subject: string;
  status: "sent" | "failed";
  error: string | null;
  mailer: string;
  created_at: string;
  body_text?: string;
}

export interface EmailLogFilters {
  to: string;
  subject: string;
  status: string;
  from: string;
  until: string;
  q: string;
}

export const EMPTY_EMAIL_FILTERS: EmailLogFilters = {
  to: "",
  subject: "",
  status: "",
  from: "",
  until: "",
  q: "",
};

const FILTER_KEYS = ["to", "subject", "status", "from", "until", "q"] as const;

/** Query string for email-log filters (blank fields dropped). */
export function emailLogQuery(f: Partial<EmailLogFilters>): string {
  const q = new URLSearchParams();
  for (const k of FILTER_KEYS) {
    const v = f[k]?.trim();
    if (v) q.set(k, v);
  }
  return q.toString();
}

function useDebounced<T>(v: T, ms = 300): T {
  const [d, setD] = useState(v);
  useEffect(() => {
    const id = setTimeout(() => setD(v), ms);
    return () => clearTimeout(id);
  }, [v, ms]);
  return d;
}

function EmailLogView({ admin }: { admin: boolean }) {
  const { t, lang } = useI18n();
  const [f, setF] = useState<EmailLogFilters>(EMPTY_EMAIL_FILTERS);
  const [open, setOpen] = useState<string | null>(null);
  const df = useDebounced(f);
  const set = (k: keyof EmailLogFilters, v: string) => setF((p) => ({ ...p, [k]: v }));
  const base = admin ? "/admin/email-log" : "/client/emails";
  const qs = emailLogQuery(admin ? { ...df, q: "" } : { q: df.q });
  const active = admin
    ? emailLogQuery({ to: f.to, subject: f.subject, status: f.status, from: f.from, until: f.until }) !== ""
    : f.q.trim() !== "";
  const list = useQuery({
    queryKey: [admin ? "admin" : "client", "email-log", qs],
    queryFn: () =>
      api<{ items: EmailLogEntry[]; total: number }>(
        `${base}?limit=100${qs ? `&${qs}` : ""}`,
      ),
  });
  const detail = useQuery({
    queryKey: ["email-log", open],
    enabled: !!open,
    queryFn: () => api<EmailLogEntry>(`${base}/${open}`),
  });
  const resend = useMutation({
    mutationFn: (id: string) => api(`/admin/email-log/${id}/resend`, { method: "POST" }),
    onSuccess: () => toast.success(t("emaillog.resent")),
    onError: (e) => toast.error(e instanceof ApiError ? e.message : String(e)),
  });
  return (
    <div className="flex flex-col gap-4">
      <PageHeader
        title={t(admin ? "emaillog.title_admin" : "emaillog.title")}
        description={t(admin ? "emaillog.hint_admin" : "emaillog.hint")}
      />
      {admin ? (
        <div className="flex w-full flex-col gap-2">
          <div className="grid grid-cols-1 gap-2 sm:grid-cols-2 lg:grid-cols-4">
            <Input
              placeholder={t("emaillog.filter_to")}
              aria-label={t("emaillog.filter_to")}
              value={f.to}
              onChange={(e) => set("to", e.target.value)}
            />
            <Input
              placeholder={t("emaillog.filter_subject")}
              aria-label={t("emaillog.filter_subject")}
              value={f.subject}
              onChange={(e) => set("subject", e.target.value)}
            />
            <NativeSelect
              aria-label={t("emaillog.filter_status")}
              value={f.status}
              onChange={(e) => set("status", e.target.value)}
            >
              <option value="">{t("emaillog.status_all")}</option>
              <option value="sent">{t("emaillog.status_sent")}</option>
              <option value="failed">{t("emaillog.status_failed")}</option>
            </NativeSelect>
            <div className="flex flex-wrap items-end gap-2">
              <div className="grid gap-1">
                <Label htmlFor="emaillog-from" className="text-xs">
                  {t("emaillog.filter_from")}
                </Label>
                <Input
                  id="emaillog-from"
                  type="date"
                  className="w-40"
                  value={f.from}
                  max={f.until || undefined}
                  onChange={(e) => set("from", e.target.value)}
                />
              </div>
              <div className="grid gap-1">
                <Label htmlFor="emaillog-until" className="text-xs">
                  {t("emaillog.filter_until")}
                </Label>
                <Input
                  id="emaillog-until"
                  type="date"
                  className="w-40"
                  value={f.until}
                  min={f.from || undefined}
                  onChange={(e) => set("until", e.target.value)}
                />
              </div>
              {active && (
                <Button type="button" variant="ghost" size="sm" onClick={() => setF(EMPTY_EMAIL_FILTERS)}>
                  <FunnelXIcon aria-hidden />
                  {t("emaillog.clear")}
                </Button>
              )}
            </div>
          </div>
          {typeof list.data?.total === "number" && (
            <p className="text-sm text-muted-foreground">{t("emaillog.total", { n: String(list.data.total) })}</p>
          )}
        </div>
      ) : (
        <Input
          className="max-w-sm"
          value={f.q}
          onChange={(e) => set("q", e.target.value)}
          placeholder={t("common.search")}
          aria-label={t("common.search")}
        />
      )}
      <ListCard<EmailLogEntry>
        rows={list.data?.items}
        rowKey={(r) => r.id}
        loading={list.isLoading}
        emptyIcon={EnvelopeSimpleIcon}
        emptyTitle={t("emaillog.empty")}
        columns={[
          {
            header: t("emaillog.subject"),
            primary: true,
            cell: (r) => (
              <button type="button" className="text-left font-medium hover:underline" onClick={() => setOpen(r.id)}>
                {r.subject}
              </button>
            ),
          },
          ...(admin ? [{ header: t("emaillog.recipient"), cell: (r: EmailLogEntry) => r.recipient }] : []),
          { header: t("emaillog.date"), cell: (r) => formatDateTime(r.created_at, lang) },
          {
            header: t("emaillog.status"),
            cell: (r) => (
              <Badge variant={r.status === "sent" ? "secondary" : "destructive"}>
                {t(`emaillog.status_${r.status}`)}
              </Badge>
            ),
          },
          ...(admin
            ? [
                {
                  header: "",
                  cell: (r: EmailLogEntry) => (
                    <Button size="sm" variant="outline" disabled={resend.isPending} onClick={() => resend.mutate(r.id)}>
                      <ArrowClockwiseIcon aria-hidden />
                      {t("emaillog.resend")}
                    </Button>
                  ),
                },
              ]
            : []),
        ]}
      />
      <Dialog open={!!open} onOpenChange={(o) => !o && setOpen(null)}>
        <DialogContent className="sm:max-w-2xl">
          <DialogHeader>
            <DialogTitle>{detail.data?.subject ?? t("emaillog.title")}</DialogTitle>
          </DialogHeader>
          {detail.isLoading || !detail.data ? (
            <Skeleton className="h-40 w-full" />
          ) : (
            <div className="flex flex-col gap-2 text-sm">
              <p className="text-muted-foreground">
                {detail.data.recipient} · {formatDateTime(detail.data.created_at, lang)} · {detail.data.template}
              </p>
              {detail.data.error && <p className="text-destructive">{detail.data.error}</p>}
              <pre className="max-h-[60vh] overflow-auto whitespace-pre-wrap rounded-md border bg-muted p-3 font-sans">
                {detail.data.body_text}
              </pre>
            </div>
          )}
        </DialogContent>
      </Dialog>
    </div>
  );
}

export function AdminEmailLogPage() {
  return <EmailLogView admin />;
}

export function ClientEmailHistoryPage() {
  return <EmailLogView admin={false} />;
}
