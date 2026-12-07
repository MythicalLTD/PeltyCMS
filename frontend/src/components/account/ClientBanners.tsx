import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { InfoIcon, CheckCircleIcon, WarningIcon, WarningCircleIcon, XIcon } from "@phosphor-icons/react";
import { Link } from "react-router";
import { Button } from "@/components/ui/button";
import { api } from "@/lib/api";
import { useI18n } from "@/lib/i18n";
import { cn } from "@/lib/utils";

export interface ClientBanner {
  id: string;
  title: string;
  body: string;
  tone: "info" | "success" | "warning" | "danger" | string;
  link_url: string;
  link_label: string;
  dismissible: boolean;
}

const TONE = {
  info: { icon: InfoIcon, cls: "border-primary/30 bg-primary/10" },
  success: { icon: CheckCircleIcon, cls: "border-success/40 bg-success/10" },
  warning: { icon: WarningIcon, cls: "border-warning/50 bg-warning/10" },
  danger: { icon: WarningCircleIcon, cls: "border-destructive/40 bg-destructive/10" },
} as const;

/** Signed-in client area alert bar (WHMCS-style banners), dismissible per account. */
export function ClientBanners() {
  const { t } = useI18n();
  const qc = useQueryClient();
  const { data } = useQuery({
    queryKey: ["client", "banners"],
    queryFn: () => api<{ items: ClientBanner[] }>("/client/banners"),
  });
  const dismiss = useMutation({
    mutationFn: (id: string) => api(`/client/banners/${id}/dismiss`, { method: "POST" }),
    onSuccess: () => void qc.invalidateQueries({ queryKey: ["client", "banners"] }),
  });
  const items = data?.items ?? [];
  if (items.length === 0) return null;
  return (
    <div className="mb-4 flex flex-col gap-2" data-testid="client-banners" role="region" aria-label={t("banners.region")}>
      {items.map((b) => {
        const tone = TONE[b.tone as keyof typeof TONE] ?? TONE.info;
        const Icon = tone.icon;
        const link = b.link_url?.trim() ?? "";
        const label = b.link_label?.trim() || t("banners.learn_more");
        return (
          <aside key={b.id} data-testid="client-banner" data-tone={b.tone} className={cn("flex items-start gap-2 rounded-md border py-2 pr-1 pl-3 text-sm", tone.cls)}>
            <Icon aria-hidden className="mt-0.5 size-4 shrink-0" />
            <div className="min-w-0 flex-1">
              <p className="font-medium">{b.title}</p>
              {b.body.trim() && <p className="mt-0.5 whitespace-pre-wrap text-muted-foreground">{b.body}</p>}
              {link && (link.startsWith("/")
                ? <Link to={link} className="mt-1 inline-block underline">{label}</Link>
                : <a href={link} target="_blank" rel="noopener noreferrer" className="mt-1 inline-block underline">{label}</a>)}
            </div>
            {b.dismissible && (
              <Button
                size="icon"
                variant="ghost"
                className="size-9 shrink-0 sm:size-8"
                aria-label={t("banners.dismiss")}
                disabled={dismiss.isPending}
                onClick={() => dismiss.mutate(b.id)}
              >
                <XIcon aria-hidden />
              </Button>
            )}
          </aside>
        );
      })}
    </div>
  );
}
