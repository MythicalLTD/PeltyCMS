import { useState } from "react";
import { CopyIcon, KeyIcon } from "@phosphor-icons/react";
import { toast } from "sonner";
import { useMutation } from "@tanstack/react-query";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { api, ApiError } from "@/lib/api";
import { useI18n } from "@/lib/i18n";

type EppResponse = { code: string; emailed?: boolean };

/** Reveal / copy the transfer-out (EPP) auth code for an active unlocked domain. */
export function EppCodeReveal({
  endpoint,
  locked,
  hint,
}: {
  endpoint: string;
  locked: boolean;
  /** Extra hint under the control (admin vs client wording). */
  hint?: string;
}) {
  const { t, tCode } = useI18n();
  const [epp, setEpp] = useState<string | null>(null);
  const reveal = useMutation({
    mutationFn: () => api<EppResponse>(endpoint, { method: "POST", body: { email: true } }),
    onSuccess: (r) => {
      setEpp(r.code);
      if (r.emailed) toast.success(t("domains.epp_emailed"));
    },
    onError: (e) => toast.error(e instanceof ApiError ? tCode(e.code) : t("error.internal")),
  });
  return (
    <div className="grid gap-2 border-t pt-3">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <span className="flex items-center gap-2 text-muted-foreground"><KeyIcon aria-hidden />{t("domains.epp_code")}</span>
        {!epp && (
          <Button size="sm" variant="outline" disabled={locked || reveal.isPending} onClick={() => reveal.mutate()}>
            {t("domains.epp_reveal")}
          </Button>
        )}
      </div>
      {locked && !epp && <p className="text-xs text-muted-foreground">{t("domains.epp_locked_hint")}</p>}
      {epp && (
        <div className="flex items-center gap-2">
          <Input readOnly value={epp} className="font-mono" aria-label={t("domains.epp_code")} onFocus={(e) => e.currentTarget.select()} />
          <Button size="icon" variant="outline" aria-label={t("domains.epp_copy")} onClick={() => { void navigator.clipboard?.writeText(epp); toast.success(t("domains.epp_copied")); }}><CopyIcon aria-hidden /></Button>
        </div>
      )}
      <p className="text-xs text-muted-foreground">{hint ?? t("domains.epp_hint")}</p>
    </div>
  );
}
