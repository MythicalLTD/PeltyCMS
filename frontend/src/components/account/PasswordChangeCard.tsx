import { StepUpCodeField } from "@/components/account/StepUpCodeField";
import { PasswordRequirementsList } from "@/components/account/PasswordRequirementsList";
import { useState } from "react";
import { useQuery } from "@tanstack/react-query";
import { toast } from "sonner";
import { Button } from "@/components/ui/button";
import { Card, CardContent, CardHeader, CardTitle } from "@/components/ui/card";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { api, ApiError } from "@/lib/api";
import { useI18n } from "@/lib/i18n";
import {
  fetchPasswordRequirements,
  passwordMeetsRequirements,
  passwordRequirementsHint,
} from "@/lib/passwordRequirements";

/** Change the own password (current password + 2FA code when enabled). */
export function PasswordChangeCard() {
  const { t, tCode } = useI18n();
  const [cur, setCur] = useState("");
  const [next, setNext] = useState("");
  const [code, setCode] = useState("");
  const [busy, setBusy] = useState(false);
  const reqs = useQuery({
    queryKey: ["auth", "password-requirements"],
    queryFn: fetchPasswordRequirements,
    staleTime: 60_000,
  });
  const hint = passwordRequirementsHint(reqs.data, t("field.password_rules"), t);
  const policyOk = passwordMeetsRequirements(reqs.data, next);
  const submit = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!policyOk) {
      toast.error(t("error.password_complexity"));
      return;
    }
    setBusy(true);
    try {
      await api("/auth/password/change", { method: "POST", body: { current_password: cur, new_password: next, code } });
      setCur("");
      setNext("");
      setCode("");
      toast.success(t("pwchange.done"));
    } catch (err) {
      toast.error(err instanceof ApiError ? tCode(err.code) : t("error.internal"));
    } finally {
      setBusy(false);
    }
  };
  return (
    <Card>
      <CardHeader><CardTitle>{t("pwchange.title")}</CardTitle></CardHeader>
      <CardContent>
        <form onSubmit={submit} className="grid gap-4 sm:max-w-md">
          <div className="grid gap-2"><Label htmlFor="pw-cur">{t("pwchange.current")}</Label><Input id="pw-cur" type="password" autoComplete="current-password" value={cur} onChange={(e) => setCur(e.target.value)} required /></div>
          <div className="grid gap-2">
            <Label htmlFor="pw-new">{t("pwchange.new")}</Label>
            <Input id="pw-new" type="password" autoComplete="new-password" value={next} onChange={(e) => setNext(e.target.value)} aria-describedby="pw-new-hint" required />
            <p id="pw-new-hint" className="text-sm text-muted-foreground">{hint}</p>
            <PasswordRequirementsList requirements={reqs.data} password={next} />
          </div>
          <StepUpCodeField id="pw-code" value={code} onChange={setCode} />
          <div><Button type="submit" disabled={busy || !cur || !next || !policyOk}>{t("common.save")}</Button></div>
        </form>
      </CardContent>
    </Card>
  );
}
