import { useState } from "react";
import { EnvelopeSimpleIcon, XIcon } from "@phosphor-icons/react";
import { Button } from "@/components/ui/button";
import { api } from "@/lib/api";
import { usePublicGeneral } from "@/lib/admin/general";
import { isStaff, useMe } from "@/lib/auth";
import { useI18n } from "@/lib/i18n";

const DISMISS_KEY = "pelty_verify_banner_dismissed";

function wasDismissed(): boolean {
  try {
    return sessionStorage.getItem(DISMISS_KEY) === "1";
  } catch {
    return false;
  }
}

/** Compact one-line nudge for signed-in users with an unverified address; resend + dismiss (per session). */
export function VerifyBanner() {
  const { t } = useI18n();
  const { data: me } = useMe();
  const { data: general } = usePublicGeneral();
  const gate = !!general?.ordering?.require_email_verification;
  const [state, setState] = useState<"idle" | "busy" | "sent" | "error">("idle");
  const [dismissed, setDismissed] = useState(wasDismissed);
  // Staff accounts are managed by admins, so the reminder is client-only.
  // When the verify gate is on, the banner cannot be dismissed.
  if (!me || me.email_verified !== false || isStaff(me) || (!gate && dismissed)) return null;
  return (
    <output data-testid="verify-banner" className="mb-4 flex items-center gap-2 rounded-md border border-warning/40 bg-warning/10 py-1 pr-1 pl-3 text-sm">
      <EnvelopeSimpleIcon aria-hidden className="size-4 shrink-0" />
      <span className="min-w-0 flex-1 truncate sm:whitespace-normal">
        {state === "sent" || state === "error" ? t(state === "sent" ? "auth.verify.resent" : "common.error") : (
          <>
            <span className="sm:hidden">{t(gate ? "auth.verify.gate_short" : "auth.verify.banner_short")}</span>
            <span className="hidden sm:inline">{t(gate ? "auth.verify.gate" : "auth.verify.banner")}</span>
          </>
        )}
      </span>
      {state !== "sent" && (
        <Button
          size="sm"
          variant="ghost"
          className="h-9 shrink-0 px-2 sm:h-8"
          disabled={state === "busy"}
          onClick={async () => {
            setState("busy");
            try {
              await api("/auth/email/resend", { method: "POST" });
              setState("sent");
            } catch {
              setState("error");
            }
          }}
        >
          {t("auth.verify.resend")}
        </Button>
      )}
      {!gate && (
        <Button
          size="icon"
          variant="ghost"
          className="size-9 shrink-0 sm:size-8"
          aria-label={t("auth.verify.dismiss")}
          data-testid="verify-banner-dismiss"
          onClick={() => {
            try {
              sessionStorage.setItem(DISMISS_KEY, "1");
            } catch {
              /* storage unavailable: dismiss for this render tree only */
            }
            setDismissed(true);
          }}
        >
          <XIcon aria-hidden />
        </Button>
      )}
    </output>
  );
}

/** Order / ticket form block when the provider requires a confirmed email. */
export function EmailVerifyGate({ className }: { className?: string }) {
  const { t } = useI18n();
  const { data: me } = useMe();
  const { data: general } = usePublicGeneral();
  const [state, setState] = useState<"idle" | "busy" | "sent" | "error">("idle");
  if (!me || me.email_verified !== false || isStaff(me) || !general?.ordering?.require_email_verification) {
    return null;
  }
  return (
    <div data-testid="email-verify-gate" className={className ?? "rounded-md border border-warning/40 bg-warning/10 p-4 text-sm"}>
      <p className="font-medium">{t("auth.verify.gate_title")}</p>
      <p className="mt-1 text-muted-foreground">{t("auth.verify.gate_help")}</p>
      <div className="mt-3 flex flex-wrap items-center gap-2">
        <Button
          size="sm"
          disabled={state === "busy" || state === "sent"}
          onClick={async () => {
            setState("busy");
            try {
              await api("/auth/email/resend", { method: "POST" });
              setState("sent");
            } catch {
              setState("error");
            }
          }}
        >
          {t("auth.verify.resend")}
        </Button>
        {state === "sent" && <span className="text-muted-foreground">{t("auth.verify.resent")}</span>}
        {state === "error" && <span className="text-destructive">{t("common.error")}</span>}
      </div>
    </div>
  );
}

/** @deprecated Prefer EmailVerifyGate. */
export const EmailVerifyOrderGate = EmailVerifyGate;

/** True when signed-in clients must confirm email before ordering or opening tickets. */
export function useEmailVerifyBlocksClientActions(): boolean {
  const { data: me } = useMe();
  const { data: general } = usePublicGeneral();
  return !!me && me.email_verified === false && !isStaff(me) && !!general?.ordering?.require_email_verification;
}

/** @deprecated Prefer useEmailVerifyBlocksClientActions. */
export const useEmailVerifyBlocksOrder = useEmailVerifyBlocksClientActions;
