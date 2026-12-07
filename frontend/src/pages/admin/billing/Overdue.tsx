import { useState } from "react";
import { Link } from "react-router";
import { toast } from "sonner";
import { PlayIcon } from "@phosphor-icons/react";
import { useMutation, useQuery } from "@tanstack/react-query";
import { PageHeader } from "@/components/PageHeader";
import { Field, FormError } from "@/components/Field";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "@/components/ui/card";
import { Label } from "@/components/ui/label";
import { Switch } from "@/components/ui/switch";
import { api, ApiError } from "@/lib/api";
import type { AutopaySettings } from "@/lib/billing/autopay";
import { formatMoney } from "@/lib/billing/billing";
import { useI18n } from "@/lib/i18n";
import { AddFundsSettingsCard } from "@/components/billing/AddFunds";

export interface OverdueSettings {
  enabled: boolean;
  reminder_days: number[];
  first_overdue_days: number;
  second_overdue_days: number;
  third_overdue_days: number;
  late_fee_days: number;
  late_fee_fixed: string;
  late_fee_percent: string;
  suspend_days: number;
  terminate_days: number;
  cancel_unpaid_days: number;
}
export interface ReminderPreviewItem {
  invoice_id: string;
  customer_id: string;
  customer_email: string;
  number: string;
  balance: string;
  currency: string;
  due_date: string;
  days_overdue: number;
  run_date: string;
  threshold_days: number;
  notice: number;
  skipped_opt_out: boolean;
}
export interface ReminderPreview {
  enabled: boolean;
  as_of: string;
  horizon_days: number;
  reminder_days: number[];
  items: ReminderPreviewItem[];
}
interface Form {
  enabled: boolean;
  first_overdue_days: string;
  second_overdue_days: string;
  third_overdue_days: string;
  late_fee_days: string;
  late_fee_fixed: string;
  late_fee_percent: string;
  suspend_days: string;
  terminate_days: string;
  cancel_unpaid_days: string;
}

/** "1, 7,14" -> [1, 7, 14]; invalid entries are kept as NaN so the server rejects them. */
export function parseDays(s: string): number[] {
  return s.split(",").map((x) => x.trim()).filter(Boolean).map(Number);
}

/** WHMCS-style overdue notice schedule for preview (0 = off, omitted). */
export function overdueNoticeSchedule(s: Pick<OverdueSettings, "first_overdue_days" | "second_overdue_days" | "third_overdue_days">): { notice: 1 | 2 | 3; days: number }[] {
  return ([
    { notice: 1 as const, days: s.first_overdue_days },
    { notice: 2 as const, days: s.second_overdue_days },
    { notice: 3 as const, days: s.third_overdue_days },
  ]).filter((x) => Number.isFinite(x.days) && x.days > 0);
}

/** Group preview rows by run_date for the admin table. */
export function groupPreviewByRunDate(items: ReminderPreviewItem[]): { run_date: string; rows: ReminderPreviewItem[] }[] {
  const map = new Map<string, ReminderPreviewItem[]>();
  for (const item of items) {
    const list = map.get(item.run_date) ?? [];
    list.push(item);
    map.set(item.run_date, list);
  }
  return [...map.entries()].map(([run_date, rows]) => ({ run_date, rows }));
}

const toForm = (s: OverdueSettings): Form => ({
  enabled: s.enabled,
  first_overdue_days: String(s.first_overdue_days ?? s.reminder_days[0] ?? 0),
  second_overdue_days: String(s.second_overdue_days ?? s.reminder_days[1] ?? 0),
  third_overdue_days: String(s.third_overdue_days ?? s.reminder_days[2] ?? 0),
  late_fee_days: String(s.late_fee_days),
  late_fee_fixed: s.late_fee_fixed,
  late_fee_percent: s.late_fee_percent,
  suspend_days: String(s.suspend_days),
  terminate_days: String(s.terminate_days ?? 0),
  cancel_unpaid_days: String(s.cancel_unpaid_days ?? 0),
});

function AutopayCard() {
  const { t, tCode } = useI18n();
  const { data } = useQuery({ queryKey: ["admin", "settings", "autopay"], queryFn: () => api<AutopaySettings>("/admin/settings/autopay") });
  const [form, setForm] = useState<{ enabled: boolean; retry_days: string } | null>(
    data ? { enabled: data.enabled, retry_days: data.retry_days.join(", ") } : null,
  );
  const [seen, setSeen] = useState(data);
  if (data !== seen) {
    setSeen(data);
    if (data !== undefined) setForm({ enabled: data.enabled, retry_days: data.retry_days.join(", ") });
  }
  const [error, setError] = useState<string | null>(null);
  const fail = (e: unknown) => setError(e instanceof ApiError ? tCode(e.code) : t("error.internal"));
  const save = useMutation({
    mutationFn: (f: { enabled: boolean; retry_days: string }) => api<AutopaySettings>("/admin/settings/autopay", { method: "PUT", body: { enabled: f.enabled, retry_days: parseDays(f.retry_days) } }),
    onSuccess: (s) => { setForm({ enabled: s.enabled, retry_days: s.retry_days.join(", ") }); setError(null); toast.success(t("common.saved")); },
    onError: fail,
  });
  const run = useMutation({
    mutationFn: () => api<{ attempts: number; succeeded: number; failed: number }>("/admin/autopay/run", { method: "POST", body: {} }),
    onSuccess: (r) => toast.success(t("admin.autopay.ran", { attempts: r.attempts, succeeded: r.succeeded, failed: r.failed })),
    onError: fail,
  });
  return (
    <Card data-testid="autopay-settings">
      <CardHeader className="flex flex-row items-start justify-between gap-2">
        <CardTitle>{t("admin.autopay.title")}</CardTitle>
        <Button size="sm" variant="outline" onClick={() => run.mutate()} disabled={run.isPending}><PlayIcon aria-hidden />{t("admin.autopay.run_now")}</Button>
      </CardHeader>
      <CardContent>
        {form && (
          <form className="flex flex-col gap-4" onSubmit={(e) => { e.preventDefault(); save.mutate(form); }}>
            <FormError message={error} />
            <div className="flex items-start justify-between gap-4">
              <div className="flex flex-col gap-1">
                <Label htmlFor="ap-enabled">{t("admin.autopay.enabled")}</Label>
                <p className="text-sm text-muted-foreground">{t("admin.autopay.enabled_hint")}</p>
              </div>
              <Switch id="ap-enabled" checked={form.enabled} onCheckedChange={(v) => setForm({ ...form, enabled: v })} />
            </div>
            <Field id="ap-retry" label={t("admin.autopay.retry_days")} hint={t("admin.autopay.retry_days_hint")} autoComplete="off" value={form.retry_days} onChange={(e) => setForm({ ...form, retry_days: e.target.value })} />
            <div><Button type="submit" disabled={save.isPending}>{t("common.save")}</Button></div>
          </form>
        )}
      </CardContent>
    </Card>
  );
}

export function AdminOverduePage() {
  const { t, tCode } = useI18n();
  const { data } = useQuery({ queryKey: ["admin", "settings", "overdue"], queryFn: () => api<OverdueSettings>("/admin/settings/overdue") });
  const [form, setForm] = useState<Form | null>(data ? toForm(data) : null);
  const [seen, setSeen] = useState(data);
  if (data !== seen) {
    setSeen(data);
    if (data !== undefined) setForm(toForm(data));
  }
  const [error, setError] = useState<string | null>(null);
  const fail = (e: unknown) => setError(e instanceof ApiError ? tCode(e.code) : t("error.internal"));
  const save = useMutation({
    mutationFn: (f: Form) => {
      const first = Number(f.first_overdue_days) || 0;
      const second = Number(f.second_overdue_days) || 0;
      const third = Number(f.third_overdue_days) || 0;
      return api<OverdueSettings>("/admin/settings/overdue", {
        method: "PUT",
        body: {
          enabled: f.enabled,
          first_overdue_days: first,
          second_overdue_days: second,
          third_overdue_days: third,
          reminder_days: [first, second, third].filter((d) => d > 0),
          late_fee_days: Number(f.late_fee_days) || 0,
          late_fee_fixed: f.late_fee_fixed.trim() || "0",
          late_fee_percent: f.late_fee_percent.trim() || "0",
          suspend_days: Number(f.suspend_days) || 0,
          terminate_days: Number(f.terminate_days) || 0,
          cancel_unpaid_days: Number(f.cancel_unpaid_days) || 0,
        },
      });
    },
    onSuccess: (s) => { setForm(toForm(s)); setError(null); toast.success(t("common.saved")); },
    onError: fail,
  });
  const run = useMutation({
    mutationFn: () => api<{ reminders: number; late_fees: number; suspended: number }>("/admin/overdue/run", { method: "POST" }),
    onSuccess: (r) => toast.success(t("admin.overdue.ran", { reminders: r.reminders, late_fees: r.late_fees, suspended: r.suspended })),
    onError: fail,
  });
  const preview = useQuery({
    queryKey: ["admin", "overdue", "reminder-preview"],
    queryFn: () => api<ReminderPreview>("/admin/overdue/reminder-preview?days=14"),
  });
  const text = (k: Exclude<keyof Form, "enabled">) => ({ value: form?.[k] ?? "", onChange: (e: { target: { value: string } }) => form && setForm({ ...form, [k]: e.target.value }) });
  const schedule = form
    ? overdueNoticeSchedule({
        first_overdue_days: Number(form.first_overdue_days) || 0,
        second_overdue_days: Number(form.second_overdue_days) || 0,
        third_overdue_days: Number(form.third_overdue_days) || 0,
      })
    : [];
  const noticeLabel = (n: 1 | 2 | 3) =>
    n === 1 ? t("admin.overdue.first_notice_short") : n === 2 ? t("admin.overdue.second_notice_short") : t("admin.overdue.third_notice_short");
  const grouped = groupPreviewByRunDate(preview.data?.items ?? []);
  return (
    <div className="flex flex-col gap-4">
      <PageHeader title={t("admin.overdue.title")} description={t("admin.overdue.subtitle")}
        actions={<Button variant="outline" onClick={() => run.mutate()} disabled={run.isPending}><PlayIcon aria-hidden />{t("admin.overdue.run_now")}</Button>} />
      <Card>
        <CardHeader><CardTitle>{t("admin.overdue.settings")}</CardTitle></CardHeader>
        <CardContent>
          {form && (
            <form className="flex flex-col gap-4" onSubmit={(e) => { e.preventDefault(); save.mutate(form); }}>
              <FormError message={error} />
              <div className="flex items-start justify-between gap-4">
                <div className="flex flex-col gap-1">
                  <Label htmlFor="od-enabled">{t("admin.overdue.enabled")}</Label>
                  <p className="text-sm text-muted-foreground">{t("admin.overdue.enabled_hint")}</p>
                </div>
                <Switch id="od-enabled" checked={form.enabled} onCheckedChange={(v) => setForm({ ...form, enabled: v })} />
              </div>
              <div className="space-y-2">
                <p className="text-sm font-medium">{t("admin.overdue.reminders_heading")}</p>
                <p className="text-sm text-muted-foreground">{t("admin.overdue.reminders_hint")}</p>
                <div className="grid gap-3 *:min-w-0 sm:grid-cols-3">
                  <Field id="od-first" label={t("admin.overdue.first_overdue_days")} hint={t("admin.overdue.zero_off")} type="number" min={0} max={365} {...text("first_overdue_days")} />
                  <Field id="od-second" label={t("admin.overdue.second_overdue_days")} hint={t("admin.overdue.zero_off")} type="number" min={0} max={365} {...text("second_overdue_days")} />
                  <Field id="od-third" label={t("admin.overdue.third_overdue_days")} hint={t("admin.overdue.zero_off")} type="number" min={0} max={365} {...text("third_overdue_days")} />
                </div>
                {schedule.length > 0 && (
                  <div className="flex flex-wrap gap-1 pt-1" data-testid="overdue-reminder-schedule">
                    {schedule.map((s) => (
                      <Badge key={s.notice} variant="secondary">{noticeLabel(s.notice)}: {t("admin.overdue.schedule_day", { days: s.days })}</Badge>
                    ))}
                  </div>
                )}
              </div>
              <div className="grid gap-3 *:min-w-0 sm:grid-cols-2">
                <Field id="od-suspend" label={t("admin.overdue.suspend_days")} hint={t("admin.overdue.zero_off")} type="number" min={0} max={730} {...text("suspend_days")} />
                <Field id="od-terminate" label={t("admin.overdue.terminate_days")} hint={t("admin.overdue.terminate_hint")} type="number" min={0} max={730} {...text("terminate_days")} />
                <Field id="od-void" label={t("admin.overdue.cancel_unpaid_days")} hint={t("admin.overdue.cancel_unpaid_hint")} type="number" min={0} max={730} {...text("cancel_unpaid_days")} />
                <Field id="od-fee-days" label={t("admin.overdue.late_fee_days")} hint={t("admin.overdue.zero_off")} type="number" min={0} max={365} {...text("late_fee_days")} />
                <Field id="od-fee-fixed" label={t("admin.overdue.late_fee_fixed")} inputMode="decimal" {...text("late_fee_fixed")} />
                <Field id="od-fee-pct" label={t("admin.overdue.late_fee_percent")} hint={t("admin.overdue.late_fee_percent_hint")} inputMode="decimal" {...text("late_fee_percent")} />
              </div>
              <div><Button type="submit" disabled={save.isPending}>{t("common.save")}</Button></div>
            </form>
          )}
        </CardContent>
      </Card>
      <ReminderPreviewCard preview={preview.data} grouped={grouped} loading={preview.isLoading} />
      <AutopayCard />
      <AddFundsSettingsCard />
    </div>
  );
}

function ReminderPreviewCard({ preview, grouped, loading }: { preview?: ReminderPreview; grouped: { run_date: string; rows: ReminderPreviewItem[] }[]; loading: boolean }) {
  const { t, lang } = useI18n();
  const noticeLabel = (n: 1 | 2 | 3) =>
    n === 1 ? t("admin.overdue.first_notice_short") : n === 2 ? t("admin.overdue.second_notice_short") : t("admin.overdue.third_notice_short");
  return (
    <Card data-testid="overdue-reminder-preview">
      <CardHeader>
        <CardTitle>{t("admin.overdue.preview_title")}</CardTitle>
        <CardDescription>{t("admin.overdue.preview_hint", { days: preview?.horizon_days ?? 14 })}</CardDescription>
      </CardHeader>
      <CardContent className="grid gap-3 text-sm">
        {loading && <p className="text-muted-foreground">…</p>}
        {!loading && preview && !preview.enabled && <p className="text-muted-foreground">{t("admin.overdue.preview_disabled")}</p>}
        {!loading && preview?.enabled && grouped.length === 0 && <p className="text-muted-foreground">{t("admin.overdue.preview_empty")}</p>}
        {grouped.map((g) => (
          <div key={g.run_date} className="grid gap-2 rounded-md border p-3">
            <p className="font-medium">{t("admin.overdue.preview_run_date")}: <span className="tabular-nums">{g.run_date}</span></p>
            <ul className="grid gap-2">
              {g.rows.map((r) => (
                <li key={`${r.invoice_id}-${r.threshold_days}`} className="flex flex-wrap items-center justify-between gap-2">
                  <span className="min-w-0">
                    <Link className="hover:underline" to={`/admin/invoices/${r.invoice_id}`}>{r.number}</Link>
                    {" · "}
                    <Link className="text-muted-foreground hover:underline" to={`/admin/customers/${r.customer_id}`}>{r.customer_email}</Link>
                    {" · "}
                    <span className="tabular-nums">{formatMoney(r.balance, r.currency, lang)}</span>
                    {" · "}
                    <span className="text-muted-foreground">{noticeLabel((r.notice || 1) as 1 | 2 | 3)}: {t("admin.overdue.schedule_day", { days: r.threshold_days })}</span>
                  </span>
                  {r.skipped_opt_out
                    ? <Badge variant="outline">{t("admin.overdue.preview_opt_out")}</Badge>
                    : <Badge variant="secondary">{t("admin.overdue.preview_will_send")}</Badge>}
                </li>
              ))}
            </ul>
          </div>
        ))}
      </CardContent>
    </Card>
  );
}
