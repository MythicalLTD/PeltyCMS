import { useState, type FormEvent } from "react";
import { BlockSkeleton } from "@/components/PageSkeleton";
import { Link, useNavigate, useSearchParams } from "react-router";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { Button } from "@/components/ui/button";
import { Card, CardContent, CardHeader } from "@/components/ui/card";
import { Field, FormError } from "@/components/Field";
import { api, ApiError } from "@/lib/api";
import { useI18n } from "@/lib/i18n";
import { Captcha } from "@/components/Captcha";
import { fetchPasswordRequirements, passwordRequirementsHint } from "@/lib/passwordRequirements";

function useErr() {
  const { t, tCode } = useI18n();
  return (e: unknown) => (e instanceof ApiError ? e.message || tCode(e.code) : t("common.error"));
}

export function ForgotPasswordPage() {
  const { t } = useI18n();
  const msg = useErr();
  const [email, setEmail] = useState("");
  const [sent, setSent] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const submit = async (e: FormEvent) => {
    e.preventDefault();
    setBusy(true);
    setError(null);
    try {
      await api("/auth/password/forgot", { method: "POST", body: { email } });
      setSent(true);
    } catch (err) {
      setError(msg(err));
    } finally {
      setBusy(false);
    }
  };
  return (
    <Card>
      <CardHeader>
        <h1 className="text-2xl font-semibold tracking-tight">{t("auth.forgot.title")}</h1>
        <p className="text-sm text-muted-foreground">{t("auth.forgot.subtitle")}</p>
      </CardHeader>
      <CardContent>
        {sent ? (
          <output data-testid="forgot-sent" className="block rounded-md bg-success/10 px-3 py-2 text-sm text-success">{t("auth.forgot.sent")}</output>
        ) : (
          <form onSubmit={submit} className="flex flex-col gap-4" noValidate>
            <FormError message={error} />
            <Field id="email" type="email" autoComplete="email" required label={t("field.email")} placeholder={t("field.email_placeholder")} value={email} onChange={(e) => setEmail(e.target.value)} />
            <Captcha form="password_reset" />
            <Button type="submit" disabled={busy || !email.includes("@")}>{t("auth.forgot.submit")}</Button>
          </form>
        )}
        <p className="mt-4 text-center text-sm">
          <Link to="/login" className="text-primary hover:underline">{t("auth.back_to_login")}</Link>
        </p>
      </CardContent>
    </Card>
  );
}

export function ResetPasswordPage() {
  const { t } = useI18n();
  const msg = useErr();
  const navigate = useNavigate();
  const [params] = useSearchParams();
  const token = params.get("token") ?? "";
  const [pw, setPw] = useState("");
  const [pw2, setPw2] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const reqs = useQuery({ queryKey: ["auth", "password-requirements"], queryFn: fetchPasswordRequirements, staleTime: 60_000 });
  const hint = passwordRequirementsHint(reqs.data, t("field.password_rules"), t);
  const mismatch = pw2.length > 0 && pw !== pw2;
  const submit = async (e: FormEvent) => {
    e.preventDefault();
    if (pw !== pw2) return;
    setBusy(true);
    setError(null);
    try {
      await api("/auth/password/reset", { method: "POST", body: { token, password: pw } });
      navigate("/login", { replace: true, state: { reset: true } });
    } catch (err) {
      setError(msg(err));
    } finally {
      setBusy(false);
    }
  };
  return (
    <Card>
      <CardHeader>
        <h1 className="text-2xl font-semibold tracking-tight">{t("auth.reset.title")}</h1>
        <p className="text-sm text-muted-foreground">{t("auth.reset.subtitle")}</p>
      </CardHeader>
      <CardContent>
        {!token ? (
          <FormError message={t("error.invalid_token")} />
        ) : (
          <form onSubmit={submit} className="flex flex-col gap-4" noValidate>
            <FormError message={error} />
            <Field id="password" type="password" autoComplete="new-password" label={t("auth.reset.new_password")} hint={hint} value={pw} onChange={(e) => setPw(e.target.value)} />
            <Field id="password2" type="password" autoComplete="new-password" label={t("auth.reset.confirm")} value={pw2} onChange={(e) => setPw2(e.target.value)} error={mismatch ? t("auth.reset.mismatch") : undefined} />
            <Button type="submit" disabled={busy || pw.length === 0 || pw !== pw2}>{t("auth.reset.submit")}</Button>
          </form>
        )}
        <p className="mt-4 text-center text-sm">
          <Link to="/forgot-password" className="text-primary hover:underline">{t("auth.reset.request_new")}</Link>
        </p>
      </CardContent>
    </Card>
  );
}

export function VerifyEmailPage() {
  const { t } = useI18n();
  const msg = useErr();
  const qc = useQueryClient();
  const [params] = useSearchParams();
  const token = params.get("token") ?? "";
  const verify = useQuery({
    queryKey: ["auth", "email-verify", token],
    queryFn: async () => {
      await api("/auth/email/verify", { method: "POST", body: { token } });
      void qc.invalidateQueries({ queryKey: ["me"] });
      return true;
    },
    enabled: !!token,
    retry: false,
    staleTime: Infinity,
  });
  const invalid = !token;
  const err = invalid ? t("error.invalid_token") : verify.isError ? msg(verify.error) : null;
  return (
    <Card>
      <CardHeader>
        <h1 className="text-2xl font-semibold tracking-tight">{t("auth.verify.title")}</h1>
      </CardHeader>
      <CardContent className="flex flex-col gap-4">
        {!invalid && verify.isPending && <BlockSkeleton />}
        {verify.isSuccess && <output data-testid="verify-ok" className="block rounded-md bg-success/10 px-3 py-2 text-sm text-success">{t("auth.verify.done")}</output>}
        {err && <FormError message={err} />}
        <Link to="/" className="text-center text-sm text-primary hover:underline">{t("auth.verify.continue")}</Link>
      </CardContent>
    </Card>
  );
}
import { PasswordPolicyHints } from "@/components/account/PasswordPolicyHints";
import {
  DEFAULT_PASSWORD_REQUIREMENTS,
  passwordMeetsRequirements,
  type PasswordRequirements,
} from "@/lib/passwordRequirements";
  const reqQuery = useQuery({
    queryKey: ["auth", "password-requirements"],
      const r = await api<{ requirements: PasswordRequirements }>("/auth/password/requirements");
      return r.requirements ?? DEFAULT_PASSWORD_REQUIREMENTS;
    staleTime: 60_000,
  const requirements = reqQuery.data ?? DEFAULT_PASSWORD_REQUIREMENTS;
  const policyOk = passwordMeetsRequirements(pw, requirements);
    if (pw !== pw2 || !policyOk) return;
            <Field id="password" type="password" autoComplete="new-password" label={t("auth.reset.new_password")} value={pw} onChange={(e) => setPw(e.target.value)} />
            <PasswordPolicyHints password={pw} requirements={requirements} />
            <Button type="submit" disabled={busy || pw.length === 0 || pw !== pw2 || !policyOk}>{t("auth.reset.submit")}</Button>
import { PasswordRequirementsList } from "@/components/account/PasswordRequirementsList";
  fetchPasswordRequirements,
  passwordRequirementsHint,
  const reqs = useQuery({
    queryFn: fetchPasswordRequirements,
  const policyOk = passwordMeetsRequirements(reqs.data, pw);
    if (!policyOk) {
      setError(t("error.password_complexity"));
      return;
            <PasswordRequirementsList requirements={reqs.data} password={pw} />
            <Button type="submit" disabled={busy || !policyOk || pw !== pw2}>{t("auth.reset.submit")}</Button>
