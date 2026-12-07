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

interface Smtp {
  enabled: boolean; host: string; port: number; security: string; username: string; password_set: boolean;
  from_address: string; from_name: string; source: "settings" | "env" | "log"; encryption_available: boolean;
}
interface Form { enabled: boolean; host: string; port: string; security: string; username: string; password: string; from_address: string; from_name: string }

interface MailHttp {
  provider: string; mailgun_domain: string; mailgun_from: string; mailgun_eu: boolean; mailgun_api_base: string;
  mailgun_api_key_set: boolean; mailgun_webhook_key_set: boolean; brevo_from_email: string; brevo_from_name: string;
  brevo_api_base: string; brevo_api_key_set: boolean; brevo_webhook_secret_set: boolean; sandbox: boolean;
  active: string; encryption_available: boolean;
}
interface HttpForm {
  provider: string; mailgun_domain: string; mailgun_from: string; mailgun_eu: boolean; mailgun_api_base: string;
  mailgun_api_key: string; mailgun_webhook_key: string; brevo_from_email: string; brevo_from_name: string;
  brevo_api_base: string; brevo_api_key: string; brevo_webhook_secret: string; sandbox: boolean;
}

function smtpForm(data: Smtp): Form {
  return {
    enabled: data.enabled,
    host: data.host,
    port: String(data.port || 587),
    security: data.security || "starttls",
    username: data.username,
    password: "",
    from_address: data.from_address,
    from_name: data.from_name,
  };
}

function httpForm(data: MailHttp): HttpForm {
  return {
    provider: data.provider || "none",
    mailgun_domain: data.mailgun_domain,
    mailgun_from: data.mailgun_from,
    mailgun_eu: data.mailgun_eu,
    mailgun_api_base: data.mailgun_api_base,
    mailgun_api_key: "",
    mailgun_webhook_key: "",
    brevo_from_email: data.brevo_from_email,
    brevo_from_name: data.brevo_from_name,
    brevo_api_base: data.brevo_api_base,
    brevo_api_key: "",
    brevo_webhook_secret: "",
    sandbox: data.sandbox,
  };
}

export function AdminMailSettingsPage() {
  const { t, tCode } = useI18n();
  const qc = useQueryClient();
  const { data } = useQuery({ queryKey: ["admin", "settings", "smtp"], queryFn: () => api<Smtp>("/admin/settings/smtp") });
  const { data: http } = useQuery({ queryKey: ["admin", "settings", "mail-http"], queryFn: () => api<MailHttp>("/admin/settings/mail-http") });
  const [form, setForm] = useState<Form>({ enabled: false, host: "", port: "587", security: "starttls", username: "", password: "", from_address: "", from_name: "" });
  const [hf, setHf] = useState<HttpForm>({
    provider: "none", mailgun_domain: "", mailgun_from: "", mailgun_eu: false, mailgun_api_base: "",
    mailgun_api_key: "", mailgun_webhook_key: "", brevo_from_email: "", brevo_from_name: "", brevo_api_base: "",
    brevo_api_key: "", brevo_webhook_secret: "", sandbox: true,
  });
  const [error, setError] = useState<string | null>(null);
  const [httpError, setHttpError] = useState<string | null>(null);
  const [to, setTo] = useState("");
  const [httpTo, setHttpTo] = useState("");
  const [seen, setSeen] = useState(data);
  const [seenHttp, setSeenHttp] = useState(http);
  if (data !== seen) {
    setSeen(data);
    if (data !== undefined) setForm(smtpForm(data));
  }
  if (http !== seenHttp) {
    setSeenHttp(http);
    if (http !== undefined) setHf(httpForm(http));
  }
  const errMsg = (e: unknown) => (e instanceof ApiError ? tCode(e.code) : t("error.internal"));
  const save = useMutation({
    mutationFn: (clear: boolean) => api<Smtp>("/admin/settings/smtp", { method: "PUT", body: { ...form, port: Number(form.port) || 0, password: form.password || null, clear_password: clear } }),
    onSuccess: (d) => { setError(null); qc.setQueryData(["admin", "settings", "smtp"], d); qc.invalidateQueries({ queryKey: ["admin", "settings", "mail-http"] }); toast.success(t("common.saved")); },
    onError: (e) => setError(errMsg(e)),
  });
  const test = useMutation({
    mutationFn: () => api<{ ok: boolean; error: string | null }>("/admin/settings/smtp/test", { method: "POST", body: { to } }),
    onSuccess: (r) => (r.ok ? toast.success(t("smtp.test_ok")) : toast.error(t("smtp.test_failed"), { description: r.error ?? undefined })),
    onError: (e) => toast.error(errMsg(e)),
  });
  const saveHttp = useMutation({
    mutationFn: () => api<MailHttp>("/admin/settings/mail-http", {
      method: "PUT",
      body: {
        ...hf,
        mailgun_api_key: hf.mailgun_api_key || null,
        mailgun_webhook_key: hf.mailgun_webhook_key || null,
        brevo_api_key: hf.brevo_api_key || null,
        brevo_webhook_secret: hf.brevo_webhook_secret || null,
      },
    }),
    onSuccess: (d) => { setHttpError(null); qc.setQueryData(["admin", "settings", "mail-http"], d); qc.invalidateQueries({ queryKey: ["admin", "settings", "smtp"] }); setHf(httpForm(d)); toast.success(t("common.saved")); },
    onError: (e) => setHttpError(errMsg(e)),
  });
  const testHttp = useMutation({
    mutationFn: () => api<{ ok: boolean; error: string | null; mailer: string }>("/admin/settings/mail-http/test", { method: "POST", body: { to: httpTo } }),
    onSuccess: (r) => (r.ok ? toast.success(t("smtp.test_ok")) : toast.error(t("smtp.test_failed"), { description: r.error ?? undefined })),
    onError: (e) => toast.error(errMsg(e)),
  });
  const f = (k: keyof Form) => ({ value: form[k] as string, onChange: (e: { target: { value: string } }) => setForm({ ...form, [k]: e.target.value }) });
  const bouncePath = hf.provider === "mailgun" || hf.provider === "brevo" ? `/api/v1/webhooks/mail/${hf.provider}` : null;

  return (
    <div className="flex flex-col gap-6">
      <PageHeader title={t("smtp.title")} description={t("smtp.subtitle")} />
      {data && (
        <div className="flex items-center gap-2 text-sm">
          <span className="text-muted-foreground">{t("smtp.active_source")}</span>
          <Badge variant={data.source === "log" ? "destructive" : "secondary"}>{t(`smtp.source_${data.source}`)}</Badge>
          {http && <Badge variant="outline">{t("mail_http.active")}: {http.active}</Badge>}
        </div>
      )}
      {data && !data.encryption_available && (
        <Alert variant="destructive"><WarningCircleIcon aria-hidden /><AlertDescription>{t("error.encryption_unavailable")}</AlertDescription></Alert>
      )}

      <Card>
        <CardHeader><CardTitle>{t("mail_http.title")}</CardTitle><CardDescription>{t("mail_http.subtitle")}</CardDescription></CardHeader>
        <CardContent>
          <form className="grid gap-4 *:min-w-0 sm:grid-cols-2" onSubmit={(e) => { e.preventDefault(); saveHttp.mutate(); }}>
            <div className="sm:col-span-2"><FormError message={httpError} /></div>
            <div className="flex flex-col gap-2 sm:col-span-2">
              <Label htmlFor="mail-provider">{t("mail_http.provider")}</Label>
              <Select value={hf.provider} onValueChange={(v) => setHf({ ...hf, provider: v })}>
                <SelectTrigger id="mail-provider" className="w-full"><SelectValue /></SelectTrigger>
                <SelectContent>
                  <SelectItem value="none">{t("mail_http.provider_none")}</SelectItem>
                  <SelectItem value="mailgun">{t("mail_http.provider_mailgun")}</SelectItem>
                  <SelectItem value="brevo">{t("mail_http.provider_brevo")}</SelectItem>
                </SelectContent>
              </Select>
            </div>
            <div className="flex items-center gap-3 sm:col-span-2">
              <Switch id="mail-sandbox" checked={hf.sandbox} onCheckedChange={(v) => setHf({ ...hf, sandbox: v })} />
              <Label htmlFor="mail-sandbox">{t("mail_http.sandbox")}</Label>
            </div>
            {hf.provider === "mailgun" && (
              <>
                <Field id="mg-domain" label={t("mail_http.domain")} value={hf.mailgun_domain} onChange={(e) => setHf({ ...hf, mailgun_domain: e.target.value })} />
                <Field id="mg-from" label={t("mail_http.from")} value={hf.mailgun_from} onChange={(e) => setHf({ ...hf, mailgun_from: e.target.value })} />
                <div className="flex items-center gap-3">
                  <Switch id="mg-eu" checked={hf.mailgun_eu} onCheckedChange={(v) => setHf({ ...hf, mailgun_eu: v })} />
                  <Label htmlFor="mg-eu">{t("mail_http.eu")}</Label>
                </div>
                <Field id="mg-base" label={t("mail_http.api_base")} value={hf.mailgun_api_base} onChange={(e) => setHf({ ...hf, mailgun_api_base: e.target.value })} />
                <Field id="mg-key" label={t("mail_http.api_key")} type="password" autoComplete="new-password" hint={http?.mailgun_api_key_set ? t("mail_http.api_key_keep") : undefined} value={hf.mailgun_api_key} onChange={(e) => setHf({ ...hf, mailgun_api_key: e.target.value })} />
                <Field id="mg-wh" label={t("mail_http.webhook_key")} type="password" autoComplete="new-password" hint={http?.mailgun_webhook_key_set ? t("mail_http.api_key_keep") : undefined} value={hf.mailgun_webhook_key} onChange={(e) => setHf({ ...hf, mailgun_webhook_key: e.target.value })} />
              </>
            )}
            {hf.provider === "brevo" && (
              <>
                <Field id="br-email" label={t("mail_http.from_email")} type="email" value={hf.brevo_from_email} onChange={(e) => setHf({ ...hf, brevo_from_email: e.target.value })} />
                <Field id="br-name" label={t("mail_http.from_name")} value={hf.brevo_from_name} onChange={(e) => setHf({ ...hf, brevo_from_name: e.target.value })} />
                <Field id="br-base" label={t("mail_http.api_base")} value={hf.brevo_api_base} onChange={(e) => setHf({ ...hf, brevo_api_base: e.target.value })} />
                <Field id="br-key" label={t("mail_http.api_key")} type="password" autoComplete="new-password" hint={http?.brevo_api_key_set ? t("mail_http.api_key_keep") : undefined} value={hf.brevo_api_key} onChange={(e) => setHf({ ...hf, brevo_api_key: e.target.value })} />
                <Field id="br-wh" label={t("mail_http.webhook_secret")} type="password" autoComplete="new-password" hint={http?.brevo_webhook_secret_set ? t("mail_http.api_key_keep") : undefined} value={hf.brevo_webhook_secret} onChange={(e) => setHf({ ...hf, brevo_webhook_secret: e.target.value })} />
              </>
            )}
            {bouncePath && (
              <p className="text-sm text-muted-foreground sm:col-span-2">{t("mail_http.bounce_url")}: <code className="text-xs">{bouncePath}</code></p>
            )}
            <div className="flex flex-col gap-2 sm:col-span-2 sm:flex-row">
              <Button type="submit" disabled={saveHttp.isPending}>{t("common.save")}</Button>
            </div>
          </form>
          {hf.provider !== "none" && (
            <form className="mt-4 flex flex-col gap-2 sm:flex-row sm:items-end" onSubmit={(e) => { e.preventDefault(); testHttp.mutate(); }}>
              <div className="flex-1"><Field id="http-test-to" label={t("smtp.test_to")} type="email" required value={httpTo} onChange={(e) => setHttpTo(e.target.value)} /></div>
              <Button type="submit" disabled={testHttp.isPending}><PaperPlaneTiltIcon aria-hidden />{t("smtp.send_test")}</Button>
            </form>
          )}
        </CardContent>
      </Card>

      <Card>
        <CardHeader><CardTitle>{t("smtp.server")}</CardTitle><CardDescription>{t("smtp.server_hint")}</CardDescription></CardHeader>
        <CardContent>
          <form className="grid gap-4 *:min-w-0 sm:grid-cols-2" onSubmit={(e) => { e.preventDefault(); save.mutate(false); }}>
            <div className="sm:col-span-2"><FormError message={error} /></div>
            <div className="flex items-center gap-3 sm:col-span-2">
              <Switch id="smtp-enabled" checked={form.enabled} onCheckedChange={(v) => setForm({ ...form, enabled: v })} />
              <Label htmlFor="smtp-enabled">{t("smtp.enabled")}</Label>
            </div>
            <Field id="smtp-host" label={t("smtp.host")} autoComplete="off" maxLength={253} {...f("host")} />
            <Field id="smtp-port" label={t("smtp.port")} type="number" inputMode="numeric" min={1} max={65535} {...f("port")} />
            <div className="flex flex-col gap-2">
              <Label htmlFor="smtp-security">{t("smtp.security")}</Label>
              <Select value={form.security} onValueChange={(v) => setForm({ ...form, security: v })}>
                <SelectTrigger id="smtp-security" className="w-full"><SelectValue /></SelectTrigger>
                <SelectContent>
                  <SelectItem value="starttls">{t("smtp.security_starttls")}</SelectItem>
                  <SelectItem value="tls">{t("smtp.security_tls")}</SelectItem>
                  <SelectItem value="none">{t("smtp.security_none")}</SelectItem>
                </SelectContent>
              </Select>
            </div>
            <Field id="smtp-user" label={t("smtp.username")} autoComplete="off" maxLength={255} {...f("username")} />
            <Field id="smtp-pass" label={t("smtp.password")} type="password" autoComplete="new-password"
              hint={data?.password_set ? t("smtp.password_keep") : undefined} {...f("password")} />
            <div />
            <Field id="smtp-from" label={t("smtp.from_address")} type="email" maxLength={254} {...f("from_address")} />
            <Field id="smtp-from-name" label={t("smtp.from_name")} maxLength={100} {...f("from_name")} />
            <div className="flex flex-col gap-2 sm:col-span-2 sm:flex-row">
              <Button type="submit" disabled={save.isPending}>{t("common.save")}</Button>
              {data?.password_set && (
                <Button type="button" variant="outline" disabled={save.isPending} onClick={() => save.mutate(true)}>{t("smtp.clear_password")}</Button>
              )}
            </div>
          </form>
        </CardContent>
      </Card>
      <Card>
        <CardHeader><CardTitle>{t("smtp.test")}</CardTitle><CardDescription>{t("smtp.test_hint")}</CardDescription></CardHeader>
        <CardContent>
          <form className="flex flex-col gap-2 sm:flex-row sm:items-end" onSubmit={(e) => { e.preventDefault(); test.mutate(); }}>
            <div className="flex-1"><Field id="smtp-test-to" label={t("smtp.test_to")} type="email" required value={to} onChange={(e) => setTo(e.target.value)} /></div>
            <Button type="submit" disabled={test.isPending || !data?.host}><PaperPlaneTiltIcon aria-hidden />{t("smtp.send_test")}</Button>
          </form>
        </CardContent>
      </Card>
    </div>
  );
}
