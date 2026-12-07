import { useState } from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { PaperPlaneTiltIcon, WarningCircleIcon } from "@phosphor-icons/react";
import { toast } from "sonner";
import { PageHeader } from "@/components/PageHeader";
import { Field, FormError } from "@/components/Field";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "@/components/ui/card";
import { Label } from "@/components/ui/label";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import { Switch } from "@/components/ui/switch";
import { api, ApiError } from "@/lib/api";
import { useI18n } from "@/lib/i18n";

interface Sms {
  enabled: boolean;
  provider: string;
  twilio_account_sid: string;
  twilio_from: string;
  twilio_api_base: string;
  twilio_auth_token_set: boolean;
  http_url: string;
  http_auth_set: boolean;
  source: string;
  encryption_available: boolean;
}

interface Form {
  enabled: boolean;
  provider: string;
  twilio_account_sid: string;
  twilio_from: string;
  twilio_api_base: string;
  twilio_auth_token: string;
  http_url: string;
  http_auth: string;
}

function smsForm(data: Sms): Form {
  return {
    enabled: data.enabled,
    provider: data.provider || "twilio",
    twilio_account_sid: data.twilio_account_sid,
    twilio_from: data.twilio_from,
    twilio_api_base: data.twilio_api_base,
    twilio_auth_token: "",
    http_url: data.http_url,
    http_auth: "",
  };
}

export function AdminSmsSettingsPage() {
  const { t, tCode } = useI18n();
  const qc = useQueryClient();
  const { data } = useQuery({ queryKey: ["admin", "settings", "sms"], queryFn: () => api<Sms>("/admin/settings/sms") });
  const [form, setForm] = useState<Form>({
    enabled: false,
    provider: "twilio",
    twilio_account_sid: "",
    twilio_from: "",
    twilio_api_base: "",
    twilio_auth_token: "",
    http_url: "",
    http_auth: "",
  });
  const [error, setError] = useState<string | null>(null);
  const [to, setTo] = useState("");
  const [seen, setSeen] = useState(data);
  if (data !== seen) {
    setSeen(data);
    if (data !== undefined) setForm(smsForm(data));
  }
  const errMsg = (e: unknown) => (e instanceof ApiError ? tCode(e.code) : t("error.internal"));
  const save = useMutation({
    mutationFn: (clear: "twilio" | "http" | null) =>
      api<Sms>("/admin/settings/sms", {
        method: "PUT",
        body: {
          ...form,
          twilio_auth_token: form.twilio_auth_token || null,
          http_auth: form.http_auth || null,
          clear_twilio_auth_token: clear === "twilio",
          clear_http_auth: clear === "http",
        },
      }),
    onSuccess: (d) => {
      setError(null);
      qc.setQueryData(["admin", "settings", "sms"], d);
      toast.success(t("common.saved"));
    },
    onError: (e) => setError(errMsg(e)),
  });
  const test = useMutation({
    mutationFn: () => api<{ ok: boolean; error: string | null; provider: string }>("/admin/settings/sms/test", { method: "POST", body: { to } }),
    onSuccess: (r) => (r.ok ? toast.success(t("sms.test_ok")) : toast.error(t("sms.test_failed"), { description: r.error ?? undefined })),
    onError: (e) => toast.error(errMsg(e)),
  });
  const f = (k: keyof Form) => ({ value: form[k] as string, onChange: (e: { target: { value: string } }) => setForm({ ...form, [k]: e.target.value }) });

  return (
    <div className="flex flex-col gap-6">
      <PageHeader title={t("sms.title")} description={t("sms.subtitle")} />
      {data && (
        <div className="flex items-center gap-2 text-sm">
          <span className="text-muted-foreground">{t("sms.active_source")}</span>
          <Badge variant={data.source === "log" ? "destructive" : "secondary"}>
            {data.source === "twilio" ? t("sms.source_twilio")
              : data.source === "http" ? t("sms.source_http")
              : data.source === "memory" ? t("sms.source_memory")
              : t("sms.source_log")}
          </Badge>
        </div>
      )}
      {data && !data.encryption_available && (
        <Alert variant="destructive"><WarningCircleIcon aria-hidden /><AlertDescription>{t("error.encryption_unavailable")}</AlertDescription></Alert>
      )}
      <Card>
        <CardHeader><CardTitle>{t("sms.provider")}</CardTitle><CardDescription>{t("sms.provider_hint")}</CardDescription></CardHeader>
        <CardContent>
          <form className="grid gap-4 *:min-w-0 sm:grid-cols-2" onSubmit={(e) => { e.preventDefault(); save.mutate(null); }}>
            <div className="sm:col-span-2"><FormError message={error} /></div>
            <div className="flex items-center gap-3 sm:col-span-2">
              <Switch id="sms-enabled" checked={form.enabled} onCheckedChange={(v) => setForm({ ...form, enabled: v })} />
              <Label htmlFor="sms-enabled">{t("sms.enabled")}</Label>
            </div>
            <div className="flex flex-col gap-2 sm:col-span-2">
              <Label htmlFor="sms-provider">{t("sms.provider")}</Label>
              <Select value={form.provider} onValueChange={(v) => setForm({ ...form, provider: v })}>
                <SelectTrigger id="sms-provider" className="w-full"><SelectValue /></SelectTrigger>
                <SelectContent>
                  <SelectItem value="twilio">{t("sms.provider_twilio")}</SelectItem>
                  <SelectItem value="http">{t("sms.provider_http")}</SelectItem>
                </SelectContent>
              </Select>
            </div>
            {form.provider === "twilio" && (
              <>
                <Field id="sms-sid" label={t("sms.twilio_account_sid")} autoComplete="off" maxLength={64} {...f("twilio_account_sid")} />
                <Field id="sms-from" label={t("sms.twilio_from")} autoComplete="off" maxLength={20} {...f("twilio_from")} />
                <Field id="sms-token" label={t("sms.twilio_auth_token")} type="password" autoComplete="new-password"
                  hint={data?.twilio_auth_token_set ? t("sms.secret_keep") : undefined} {...f("twilio_auth_token")} />
                <Field id="sms-base" label={t("sms.twilio_api_base")} autoComplete="off" maxLength={200} hint={t("sms.twilio_api_base_hint")} {...f("twilio_api_base")} />
              </>
            )}
            {form.provider === "http" && (
              <>
                <div className="sm:col-span-2"><Field id="sms-url" label={t("sms.http_url")} type="url" autoComplete="off" maxLength={500} {...f("http_url")} /></div>
                <div className="sm:col-span-2"><Field id="sms-auth" label={t("sms.http_auth")} type="password" autoComplete="new-password"
                  hint={data?.http_auth_set ? t("sms.secret_keep") : t("sms.http_auth_hint")} {...f("http_auth")} /></div>
              </>
            )}
            <div className="flex flex-col gap-2 sm:col-span-2 sm:flex-row">
              <Button type="submit" disabled={save.isPending}>{t("common.save")}</Button>
              {form.provider === "twilio" && data?.twilio_auth_token_set && (
                <Button type="button" variant="outline" disabled={save.isPending} onClick={() => save.mutate("twilio")}>{t("sms.clear_twilio_token")}</Button>
              )}
              {form.provider === "http" && data?.http_auth_set && (
                <Button type="button" variant="outline" disabled={save.isPending} onClick={() => save.mutate("http")}>{t("sms.clear_http_auth")}</Button>
              )}
            </div>
          </form>
        </CardContent>
      </Card>
      <Card>
        <CardHeader><CardTitle>{t("sms.test")}</CardTitle><CardDescription>{t("sms.test_hint")}</CardDescription></CardHeader>
        <CardContent>
          <form className="flex flex-col gap-2 sm:flex-row sm:items-end" onSubmit={(e) => { e.preventDefault(); test.mutate(); }}>
            <div className="flex-1"><Field id="sms-test-to" label={t("sms.test_to")} required value={to} onChange={(e) => setTo(e.target.value)} placeholder="+15551234567" /></div>
            <Button type="submit" disabled={test.isPending}><PaperPlaneTiltIcon aria-hidden />{t("sms.send_test")}</Button>
          </form>
        </CardContent>
      </Card>
    </div>
  );
}
