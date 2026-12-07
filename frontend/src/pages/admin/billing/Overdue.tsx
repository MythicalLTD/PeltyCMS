import { useState } from "react";
import { toast } from "sonner";
import { PlayIcon } from "@phosphor-icons/react";
import { useMutation, useQuery } from "@tanstack/react-query";
import { PageHeader } from "@/components/PageHeader";
import { Field, FormError } from "@/components/Field";
import { Button } from "@/components/ui/button";
import { Card, CardContent, CardHeader, CardTitle } from "@/components/ui/card";
import { Label } from "@/components/ui/label";
import { Switch } from "@/components/ui/switch";
import { api, ApiError } from "@/lib/api";
import type { AutopaySettings } from "@/lib/billing/autopay";
import { useI18n } from "@/lib/i18n";
import { AddFundsSettingsCard } from "@/components/billing/AddFunds";

export interface OverdueSettings {
  enabled: boolean;
  reminder_days: number[];
  late_fee_days: number;
  late_fee_fixed: string;
  late_fee_percent: string;
  late_fee_minimum: string;
  late_fee_interval_days: number;
  suspend_days: number;
  terminate_days: number;
  cancel_unpaid_days: number;
}
interface Form { enabled: boolean; reminder_days: string; late_fee_days: string; late_fee_fixed: string; late_fee_percent: string; late_fee_minimum: string; late_fee_interval_days: string; suspend_days: string; terminate_days: string; cancel_unpaid_days: string }

/** "1, 7,14" -> [1, 7, 14]; invalid entries are kept as NaN so the server rejects them. */
export function parseDays(s: string): number[] {
  return s.split(",").map((x) => x.trim()).filter(Boolean).map(Number);
}

const toForm = (s: OverdueSettings): Form => ({
  enabled: s.enabled,
  reminder_days: s.reminder_days.join(", "),
  late_fee_days: String(s.late_fee_days),
  late_fee_fixed: s.late_fee_fixed,
  late_fee_percent: s.late_fee_percent,
  late_fee_minimum: s.late_fee_minimum ?? "0",
  late_fee_interval_days: String(s.late_fee_interval_days ?? 0),
  suspend_days: String(s.suspend_days),
  terminate_days: String(s.terminate_days ?? 0),
  cancel_unpaid_days: String(s.cancel_unpaid_days ?? 0),
});

/** Days-overdue thresholds for the first late fee and recurring interest. */
export function lateFeeThresholds(lateFeeDays: number, intervalDays: number, daysOverdue: number): number[] {
  if (lateFeeDays <= 0 || daysOverdue < lateFeeDays) return [];
  const out = [lateFeeDays];
  if (intervalDays > 0) {
    let t = lateFeeDays + intervalDays;
    while (t <= daysOverdue && out.length < 24) {
      out.push(t);
      t += intervalDays;
    }
  }
  return out;
}

export interface OverdueRunReport {
  reminders: number;
  late_fees: number;
  suspended: number;
  terminated?: number;
  voided?: number;
}

/** Locale key + params for the manual overdue run toast. */
export function overdueRunToastKey(r: OverdueRunReport): { key: "admin.overdue.ran" | "admin.overdue.ran_extended"; params: Record<string, number> } {
  const terminated = r.terminated ?? 0;
  const voided = r.voided ?? 0;
  const base = {
    reminders: r.reminders,
    late_fees: r.late_fees,
    suspended: r.suspended,
  };
  if (terminated > 0 || voided > 0) {
    return { key: "admin.overdue.ran_extended", params: { ...base, terminated, voided } };
  }
  return { key: "admin.overdue.ran", params: base };
}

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
    mutationFn: (f: Form) => api<OverdueSettings>("/admin/settings/overdue", { method: "PUT", body: {
      enabled: f.enabled,
      reminder_days: parseDays(f.reminder_days),
      late_fee_days: Number(f.late_fee_days) || 0,
      late_fee_fixed: f.late_fee_fixed.trim() || "0",
      late_fee_percent: f.late_fee_percent.trim() || "0",
      late_fee_minimum: f.late_fee_minimum.trim() || "0",
      late_fee_interval_days: Number(f.late_fee_interval_days) || 0,
      suspend_days: Number(f.suspend_days) || 0,
      terminate_days: Number(f.terminate_days) || 0,
      cancel_unpaid_days: Number(f.cancel_unpaid_days) || 0,
    } }),
    onSuccess: (s) => { setForm(toForm(s)); setError(null); toast.success(t("common.saved")); },
    onError: fail,
  });
  const run = useMutation({
    mutationFn: () => api<OverdueRunReport>("/admin/overdue/run", { method: "POST" }),
    onSuccess: (r) => {
      const { key, params } = overdueRunToastKey(r);
      toast.success(t(key, params));
    },
    onError: fail,
  });
  const text = (k: Exclude<keyof Form, "enabled">) => ({ value: form?.[k] ?? "", onChange: (e: { target: { value: string } }) => form && setForm({ ...form, [k]: e.target.value }) });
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
              <div className="grid gap-3 *:min-w-0 sm:grid-cols-2">
                <Field id="od-reminders" label={t("admin.overdue.reminder_days")} hint={t("admin.overdue.reminder_days_hint")} autoComplete="off" {...text("reminder_days")} />
                <Field id="od-suspend" label={t("admin.overdue.suspend_days")} hint={t("admin.overdue.zero_off")} type="number" min={0} max={730} {...text("suspend_days")} />
                <Field id="od-terminate" label={t("admin.overdue.terminate_days")} hint={t("admin.overdue.terminate_hint")} type="number" min={0} max={730} {...text("terminate_days")} />
                <Field id="od-void" label={t("admin.overdue.cancel_unpaid_days")} hint={t("admin.overdue.cancel_unpaid_hint")} type="number" min={0} max={730} {...text("cancel_unpaid_days")} />
                <Field id="od-fee-days" label={t("admin.overdue.late_fee_days")} hint={t("admin.overdue.zero_off")} type="number" min={0} max={365} {...text("late_fee_days")} />
                <Field id="od-fee-fixed" label={t("admin.overdue.late_fee_fixed")} inputMode="decimal" {...text("late_fee_fixed")} />
                <Field id="od-fee-pct" label={t("admin.overdue.late_fee_percent")} hint={t("admin.overdue.late_fee_percent_hint")} inputMode="decimal" {...text("late_fee_percent")} />
                <Field id="od-fee-min" label={t("admin.overdue.late_fee_minimum")} hint={t("admin.overdue.late_fee_minimum_hint")} inputMode="decimal" {...text("late_fee_minimum")} />
                <Field id="od-fee-interval" label={t("admin.overdue.late_fee_interval_days")} hint={t("admin.overdue.late_fee_interval_hint")} type="number" min={0} max={730} {...text("late_fee_interval_days")} />
              </div>
              <div><Button type="submit" disabled={save.isPending}>{t("common.save")}</Button></div>
            </form>
          )}
        </CardContent>
      </Card>
      <AutopayCard />
      <AddFundsSettingsCard />
    </div>
  );
}
import { Badge } from "@/components/ui/badge";
  first_overdue_days: number;
  second_overdue_days: number;
  third_overdue_days: number;
interface Form {
  first_overdue_days: string;
  second_overdue_days: string;
  third_overdue_days: string;
  late_fee_days: string;
  suspend_days: string;
  terminate_days: string;
  cancel_unpaid_days: string;
/** WHMCS-style overdue notice schedule for preview (0 = off, omitted). */
export function overdueNoticeSchedule(s: Pick<OverdueSettings, "first_overdue_days" | "second_overdue_days" | "third_overdue_days">): { notice: 1 | 2 | 3; days: number }[] {
  return ([
    { notice: 1 as const, days: s.first_overdue_days },
    { notice: 2 as const, days: s.second_overdue_days },
    { notice: 3 as const, days: s.third_overdue_days },
  ]).filter((x) => Number.isFinite(x.days) && x.days > 0);
  first_overdue_days: String(s.first_overdue_days ?? s.reminder_days[0] ?? 0),
  second_overdue_days: String(s.second_overdue_days ?? s.reminder_days[1] ?? 0),
  third_overdue_days: String(s.third_overdue_days ?? s.reminder_days[2] ?? 0),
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
  const schedule = form
    ? overdueNoticeSchedule({
        first_overdue_days: Number(form.first_overdue_days) || 0,
        second_overdue_days: Number(form.second_overdue_days) || 0,
        third_overdue_days: Number(form.third_overdue_days) || 0,
      })
    : [];
  const noticeLabel = (n: 1 | 2 | 3) =>
    n === 1 ? t("admin.overdue.first_notice_short") : n === 2 ? t("admin.overdue.second_notice_short") : t("admin.overdue.third_notice_short");
              <div className="space-y-2">
                <p className="text-sm font-medium">{t("admin.overdue.reminders_heading")}</p>
                <p className="text-sm text-muted-foreground">{t("admin.overdue.reminders_hint")}</p>
                <div className="grid gap-3 *:min-w-0 sm:grid-cols-3">
                  <Field id="od-first" label={t("admin.overdue.first_overdue_days")} hint={t("admin.overdue.zero_off")} type="number" min={0} max={365} {...text("first_overdue_days")} />
                  <Field id="od-second" label={t("admin.overdue.second_overdue_days")} hint={t("admin.overdue.zero_off")} type="number" min={0} max={365} {...text("second_overdue_days")} />
                  <Field id="od-third" label={t("admin.overdue.third_overdue_days")} hint={t("admin.overdue.zero_off")} type="number" min={0} max={365} {...text("third_overdue_days")} />
                {schedule.length > 0 && (
                  <div className="flex flex-wrap gap-1 pt-1" data-testid="overdue-reminder-schedule">
                    {schedule.map((s) => (
                      <Badge key={s.notice} variant="secondary">{noticeLabel(s.notice)}: {t("admin.overdue.schedule_day", { days: s.days })}</Badge>
                    ))}
                  </div>
                )}
import { captureSchedule, type AutopaySettings } from "@/lib/billing/autopay";
interface Form { enabled: boolean; reminder_days: string; late_fee_days: string; late_fee_fixed: string; late_fee_percent: string; suspend_days: string; terminate_days: string; cancel_unpaid_days: string }
interface AutopayForm {
  process_days_before_due: string;
  attempt_only_once: boolean;
  retry_every_week_for: string;
  retry_days: string;
  cc_expiry_notice_day: string;
const toAutopayForm = (s: AutopaySettings): AutopayForm => ({
  process_days_before_due: String(s.process_days_before_due ?? 0),
  attempt_only_once: Boolean(s.attempt_only_once),
  retry_every_week_for: String(s.retry_every_week_for ?? 0),
  retry_days: (s.retry_days ?? []).join(", "),
  cc_expiry_notice_day: String(s.cc_expiry_notice_day ?? 0),
  const [form, setForm] = useState<AutopayForm | null>(data ? toAutopayForm(data) : null);
    if (data !== undefined) setForm(toAutopayForm(data));
    mutationFn: (f: AutopayForm) => {
      const processDays = Number(f.process_days_before_due) || 0;
      const weeks = Number(f.retry_every_week_for) || 0;
      const custom = f.attempt_only_once || weeks > 0 ? [] : parseDays(f.retry_days);
      return api<AutopaySettings>("/admin/settings/autopay", {
          process_days_before_due: processDays,
          attempt_only_once: f.attempt_only_once,
          retry_every_week_for: weeks,
          retry_days: custom,
          cc_expiry_notice_day: Number(f.cc_expiry_notice_day) || 0,
    onSuccess: (s) => { setForm(toAutopayForm(s)); setError(null); toast.success(t("common.saved")); },
    ? captureSchedule({
        process_days_before_due: Number(form.process_days_before_due) || 0,
        attempt_only_once: form.attempt_only_once,
        retry_every_week_for: Number(form.retry_every_week_for) || 0,
        retry_days: form.attempt_only_once || Number(form.retry_every_week_for) > 0 ? [] : parseDays(form.retry_days),
  const customMode = Boolean(form && !form.attempt_only_once && !(Number(form.retry_every_week_for) > 0));
            <p className="text-sm font-medium">{t("admin.autopay.capture_heading")}</p>
            <p className="text-sm text-muted-foreground">{t("admin.autopay.capture_hint")}</p>
            <div className="grid gap-3 *:min-w-0 sm:grid-cols-2">
              <Field id="ap-before" label={t("admin.autopay.process_days_before_due")} hint={t("admin.autopay.process_days_before_due_hint")} type="number" min={0} max={30} value={form.process_days_before_due} onChange={(e) => setForm({ ...form, process_days_before_due: e.target.value })} />
              <Field id="ap-weeks" label={t("admin.autopay.retry_every_week_for")} hint={t("admin.autopay.retry_every_week_for_hint")} type="number" min={0} max={12} value={form.retry_every_week_for} onChange={(e) => setForm({ ...form, retry_every_week_for: e.target.value })} disabled={form.attempt_only_once} />
              <Field id="ap-cc-day" label={t("admin.autopay.cc_expiry_notice_day")} hint={t("admin.autopay.cc_expiry_notice_day_hint")} type="number" min={0} max={28} value={form.cc_expiry_notice_day} onChange={(e) => setForm({ ...form, cc_expiry_notice_day: e.target.value })} />
                <Label htmlFor="ap-once">{t("admin.autopay.attempt_only_once")}</Label>
                <p className="text-sm text-muted-foreground">{t("admin.autopay.attempt_only_once_hint")}</p>
              <Switch id="ap-once" checked={form.attempt_only_once} onCheckedChange={(v) => setForm({ ...form, attempt_only_once: v })} />
            {customMode && (
              <Field id="ap-retry" label={t("admin.autopay.retry_days")} hint={t("admin.autopay.retry_days_hint")} autoComplete="off" value={form.retry_days} onChange={(e) => setForm({ ...form, retry_days: e.target.value })} />
            )}
            {schedule.length > 0 && (
              <div className="flex flex-wrap gap-1" data-testid="autopay-capture-schedule">
                {schedule.map((d, i) => (
                  <Badge key={`${i}-${d}`} variant="secondary">
                    {t("admin.autopay.schedule_attempt", { n: i + 1 })}: {d === 0 ? t("admin.autopay.schedule_due") : d < 0 ? t("admin.autopay.schedule_before", { days: -d }) : t("admin.autopay.schedule_after", { days: d })}
                  </Badge>
                ))}
            )}
import { Link } from "react-router";
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "@/components/ui/card";
import { formatMoney } from "@/lib/billing/billing";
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
  skipped_opt_out: boolean;
export interface ReminderPreview {
  as_of: string;
  horizon_days: number;
  items: ReminderPreviewItem[];
/** Group preview rows by run_date for the admin table. */
export function groupPreviewByRunDate(items: ReminderPreviewItem[]): { run_date: string; rows: ReminderPreviewItem[] }[] {
  const map = new Map<string, ReminderPreviewItem[]>();
  for (const item of items) {
    const list = map.get(item.run_date) ?? [];
    list.push(item);
    map.set(item.run_date, list);
  return [...map.entries()].map(([run_date, rows]) => ({ run_date, rows }));
  const preview = useQuery({
    queryKey: ["admin", "overdue", "reminder-preview"],
    queryFn: () => api<ReminderPreview>("/admin/overdue/reminder-preview?days=14"),
  const grouped = groupPreviewByRunDate(preview.data?.items ?? []);
      <ReminderPreviewCard preview={preview.data} grouped={grouped} loading={preview.isLoading} />
function ReminderPreviewCard({ preview, grouped, loading }: { preview?: ReminderPreview; grouped: { run_date: string; rows: ReminderPreviewItem[] }[]; loading: boolean }) {
  const { t, lang } = useI18n();
    <Card data-testid="overdue-reminder-preview">
      <CardHeader>
        <CardTitle>{t("admin.overdue.preview_title")}</CardTitle>
        <CardDescription>{t("admin.overdue.preview_hint", { days: preview?.horizon_days ?? 14 })}</CardDescription>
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
                    <span className="text-muted-foreground">{t("admin.overdue.preview_threshold")}: {r.threshold_days}</span>
                  </span>
                  {r.skipped_opt_out
                    ? <Badge variant="outline">{t("admin.overdue.preview_opt_out")}</Badge>
                    : <Badge variant="secondary">{t("admin.overdue.preview_will_send")}</Badge>}
                </li>
              ))}
            </ul>
          </div>
        ))}
  notice: number;
                    <span className="text-muted-foreground">{noticeLabel((r.notice || 1) as 1 | 2 | 3)}: {t("admin.overdue.schedule_day", { days: r.threshold_days })}</span>
  max_per_run: string;
  processing_timeout_minutes: string;
  max_per_run: String(s.max_per_run ?? 500),
  processing_timeout_minutes: String(s.processing_timeout_minutes ?? 30),
          max_per_run: Number(f.max_per_run) || 500,
          processing_timeout_minutes: Number(f.processing_timeout_minutes) || 30,
              <Field id="ap-max" label={t("admin.autopay.max_per_run")} hint={t("admin.autopay.max_per_run_hint")} type="number" min={1} max={500} value={form.max_per_run} onChange={(e) => setForm({ ...form, max_per_run: e.target.value })} />
              <Field id="ap-timeout" label={t("admin.autopay.processing_timeout_minutes")} hint={t("admin.autopay.processing_timeout_minutes_hint")} type="number" min={5} max={240} value={form.processing_timeout_minutes} onChange={(e) => setForm({ ...form, processing_timeout_minutes: e.target.value })} />
