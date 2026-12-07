import { useState } from "react";
import { toast } from "sonner";
import { PlayIcon } from "@phosphor-icons/react";
import { useMutation, useQuery } from "@tanstack/react-query";
import { PageHeader } from "@/components/PageHeader";
import { Field, FormError } from "@/components/Field";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Card, CardContent, CardHeader, CardTitle } from "@/components/ui/card";
import { Label } from "@/components/ui/label";
import { Switch } from "@/components/ui/switch";
import { api, ApiError } from "@/lib/api";
import { captureSchedule, type AutopaySettings } from "@/lib/billing/autopay";
import { useI18n } from "@/lib/i18n";
import { AddFundsSettingsCard } from "@/components/billing/AddFunds";

export interface OverdueSettings {
  enabled: boolean;
  reminder_days: number[];
  late_fee_days: number;
  late_fee_fixed: string;
  late_fee_percent: string;
  suspend_days: number;
  terminate_days: number;
  cancel_unpaid_days: number;
}
interface Form { enabled: boolean; reminder_days: string; late_fee_days: string; late_fee_fixed: string; late_fee_percent: string; suspend_days: string; terminate_days: string; cancel_unpaid_days: string }

interface AutopayForm {
  enabled: boolean;
  process_days_before_due: string;
  attempt_only_once: boolean;
  retry_every_week_for: string;
  retry_days: string;
  cc_expiry_notice_day: string;
  max_per_run: string;
  processing_timeout_minutes: string;
}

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
  suspend_days: String(s.suspend_days),
  terminate_days: String(s.terminate_days ?? 0),
  cancel_unpaid_days: String(s.cancel_unpaid_days ?? 0),
});

const toAutopayForm = (s: AutopaySettings): AutopayForm => ({
  enabled: s.enabled,
  process_days_before_due: String(s.process_days_before_due ?? 0),
  attempt_only_once: Boolean(s.attempt_only_once),
  retry_every_week_for: String(s.retry_every_week_for ?? 0),
  retry_days: (s.retry_days ?? []).join(", "),
  cc_expiry_notice_day: String(s.cc_expiry_notice_day ?? 0),
  max_per_run: String(s.max_per_run ?? 500),
  processing_timeout_minutes: String(s.processing_timeout_minutes ?? 30),
});

function AutopayCard() {
  const { t, tCode } = useI18n();
  const { data } = useQuery({ queryKey: ["admin", "settings", "autopay"], queryFn: () => api<AutopaySettings>("/admin/settings/autopay") });
  const [form, setForm] = useState<AutopayForm | null>(data ? toAutopayForm(data) : null);
  const [seen, setSeen] = useState(data);
  if (data !== seen) {
    setSeen(data);
    if (data !== undefined) setForm(toAutopayForm(data));
  }
  const [error, setError] = useState<string | null>(null);
  const fail = (e: unknown) => setError(e instanceof ApiError ? tCode(e.code) : t("error.internal"));
  const save = useMutation({
    mutationFn: (f: AutopayForm) => {
      const processDays = Number(f.process_days_before_due) || 0;
      const weeks = Number(f.retry_every_week_for) || 0;
      const custom = f.attempt_only_once || weeks > 0 ? [] : parseDays(f.retry_days);
      return api<AutopaySettings>("/admin/settings/autopay", {
        method: "PUT",
        body: {
          enabled: f.enabled,
          process_days_before_due: processDays,
          attempt_only_once: f.attempt_only_once,
          retry_every_week_for: weeks,
          retry_days: custom,
          cc_expiry_notice_day: Number(f.cc_expiry_notice_day) || 0,
          max_per_run: Number(f.max_per_run) || 500,
          processing_timeout_minutes: Number(f.processing_timeout_minutes) || 30,
        },
      });
    },
    onSuccess: (s) => { setForm(toAutopayForm(s)); setError(null); toast.success(t("common.saved")); },
    onError: fail,
  });
  const run = useMutation({
    mutationFn: () => api<{ attempts: number; succeeded: number; failed: number }>("/admin/autopay/run", { method: "POST", body: {} }),
    onSuccess: (r) => toast.success(t("admin.autopay.ran", { attempts: r.attempts, succeeded: r.succeeded, failed: r.failed })),
    onError: fail,
  });
  const schedule = form
    ? captureSchedule({
        process_days_before_due: Number(form.process_days_before_due) || 0,
        attempt_only_once: form.attempt_only_once,
        retry_every_week_for: Number(form.retry_every_week_for) || 0,
        retry_days: form.attempt_only_once || Number(form.retry_every_week_for) > 0 ? [] : parseDays(form.retry_days),
      })
    : [];
  const customMode = Boolean(form && !form.attempt_only_once && !(Number(form.retry_every_week_for) > 0));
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
            <p className="text-sm font-medium">{t("admin.autopay.capture_heading")}</p>
            <p className="text-sm text-muted-foreground">{t("admin.autopay.capture_hint")}</p>
            <div className="grid gap-3 *:min-w-0 sm:grid-cols-2">
              <Field id="ap-before" label={t("admin.autopay.process_days_before_due")} hint={t("admin.autopay.process_days_before_due_hint")} type="number" min={0} max={30} value={form.process_days_before_due} onChange={(e) => setForm({ ...form, process_days_before_due: e.target.value })} />
              <Field id="ap-weeks" label={t("admin.autopay.retry_every_week_for")} hint={t("admin.autopay.retry_every_week_for_hint")} type="number" min={0} max={12} value={form.retry_every_week_for} onChange={(e) => setForm({ ...form, retry_every_week_for: e.target.value })} disabled={form.attempt_only_once} />
              <Field id="ap-cc-day" label={t("admin.autopay.cc_expiry_notice_day")} hint={t("admin.autopay.cc_expiry_notice_day_hint")} type="number" min={0} max={28} value={form.cc_expiry_notice_day} onChange={(e) => setForm({ ...form, cc_expiry_notice_day: e.target.value })} />
              <Field id="ap-max" label={t("admin.autopay.max_per_run")} hint={t("admin.autopay.max_per_run_hint")} type="number" min={1} max={500} value={form.max_per_run} onChange={(e) => setForm({ ...form, max_per_run: e.target.value })} />
              <Field id="ap-timeout" label={t("admin.autopay.processing_timeout_minutes")} hint={t("admin.autopay.processing_timeout_minutes_hint")} type="number" min={5} max={240} value={form.processing_timeout_minutes} onChange={(e) => setForm({ ...form, processing_timeout_minutes: e.target.value })} />
            </div>
            <div className="flex items-start justify-between gap-4">
              <div className="flex flex-col gap-1">
                <Label htmlFor="ap-once">{t("admin.autopay.attempt_only_once")}</Label>
                <p className="text-sm text-muted-foreground">{t("admin.autopay.attempt_only_once_hint")}</p>
              </div>
              <Switch id="ap-once" checked={form.attempt_only_once} onCheckedChange={(v) => setForm({ ...form, attempt_only_once: v })} />
            </div>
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
              </div>
            )}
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
      suspend_days: Number(f.suspend_days) || 0,
      terminate_days: Number(f.terminate_days) || 0,
      cancel_unpaid_days: Number(f.cancel_unpaid_days) || 0,
    } }),
    onSuccess: (s) => { setForm(toForm(s)); setError(null); toast.success(t("common.saved")); },
    onError: fail,
  });
  const run = useMutation({
    mutationFn: () => api<{ reminders: number; late_fees: number; suspended: number }>("/admin/overdue/run", { method: "POST" }),
    onSuccess: (r) => toast.success(t("admin.overdue.ran", { reminders: r.reminders, late_fees: r.late_fees, suspended: r.suspended })),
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
