import { useState } from "react";
import { useQuery } from "@tanstack/react-query";
import { UserSwitchIcon } from "@phosphor-icons/react";
import { Button } from "@/components/ui/button";
import { api } from "@/lib/api";
import { useMe } from "@/lib/auth";
import { useI18n } from "@/lib/i18n";

type ImpersonationStatus = {
  active: boolean;
  admin_email?: string;
  customer_id?: string | null;
  return_path?: string;
};

async function stopImpersonation() {
  const r = await api<{ redirect: string }>("/auth/impersonation/stop", { method: "POST" }).catch(() => ({ redirect: "/login" }));
  window.location.assign(r.redirect);
}

/** Shown while staff is signed in as a client; "Return to admin" restores the staff session. */
export function ImpersonationBanner({ sticky = false }: { sticky?: boolean }) {
  const { t } = useI18n();
  const { data: me } = useMe();
  const [busy, setBusy] = useState(false);
  const q = useQuery({
    queryKey: ["impersonation", me?.id],
    queryFn: () => api<ImpersonationStatus>("/auth/impersonation"),
    enabled: !!me,
    staleTime: 30_000,
  });
  if (!q.data?.active) return null;
  return (
    <output
      data-testid="impersonation-banner"
      className={[
        "flex flex-wrap items-center gap-2 border border-warning/50 bg-warning/15 py-2 pr-2 pl-3 text-sm text-foreground",
        sticky ? "rounded-none border-x-0 border-t-0" : "mb-4 rounded-md",
      ].join(" ")}
    >
      <UserSwitchIcon aria-hidden className="size-4 shrink-0" />
      <span className="min-w-0 flex-1">
        {t("impersonation.banner", { email: me?.email ?? "", admin: q.data.admin_email ?? "" })}
      </span>
      <Button
        size="sm"
        variant="outline"
        data-testid="impersonation-stop"
        disabled={busy}
        onClick={() => {
          setBusy(true);
          void stopImpersonation();
        }}
      >
        {t("impersonation.stop")}
      </Button>
    </output>
  );
}
