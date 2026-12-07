import { useMemo, useState } from "react";
import { Link } from "react-router";
import { useQuery } from "@tanstack/react-query";
import { InfoIcon, CheckCircleIcon, WarningIcon, XCircleIcon, XIcon, MegaphoneIcon } from "@phosphor-icons/react";
import { Button } from "@/components/ui/button";
import { api } from "@/lib/api";
import {
  dismissAnnouncement,
  readDismissed,
  visibleAnnouncements,
  type AnnouncementTone,
  type ClientAnnouncement,
} from "@/lib/clientAnnouncements";
import { useI18n } from "@/lib/i18n";
import { cn } from "@/lib/utils";

const TONE: Record<AnnouncementTone, { icon: typeof InfoIcon; cls: string }> = {
  info: { icon: InfoIcon, cls: "border-primary/40 bg-primary/10" },
  success: { icon: CheckCircleIcon, cls: "border-success/40 bg-success/10" },
  warning: { icon: WarningIcon, cls: "border-warning/40 bg-warning/10" },
  danger: { icon: XCircleIcon, cls: "border-destructive/40 bg-destructive/10" },
};

/** Active timed client-area announcement banners (dismissible per browser). */
export function ClientAnnouncementBanner() {
  const { t } = useI18n();
  const q = useQuery({
    queryKey: ["client", "announcements", "active"],
    queryFn: () => api<{ items: ClientAnnouncement[] }>("/client/announcements/active"),
    staleTime: 60_000,
  });
  const [dismissed, setDismissed] = useState(() => readDismissed());
  const items = useMemo(() => visibleAnnouncements(q.data?.items ?? [], dismissed), [q.data?.items, dismissed]);
  if (items.length === 0) return null;
  return (
    <div className="mb-4 flex flex-col gap-2" data-testid="client-announcements">
      {items.map((a) => {
        const tone = TONE[a.tone] ?? TONE.info;
        const Icon = tone.icon ?? MegaphoneIcon;
        const link = a.link_url.trim();
        return (
          <output
            key={a.id}
            data-testid="client-announcement"
            data-tone={a.tone}
            className={cn("flex items-start gap-2 rounded-md border py-2 pr-1 pl-3 text-sm", tone.cls)}
          >
            <Icon aria-hidden className="mt-0.5 size-5 shrink-0" />
            <div className="min-w-0 flex-1">
              <p className="font-medium">{a.title}</p>
              <p className="whitespace-pre-wrap break-words text-muted-foreground">{a.body}</p>
              {link && (
                link.startsWith("/")
                  ? <Link to={link} className="mt-1 inline-block text-xs font-medium underline">{t("client_announcements.learn_more")}</Link>
                  : <a href={link} target="_blank" rel="noopener noreferrer" className="mt-1 inline-block text-xs font-medium underline">{t("client_announcements.learn_more")}</a>
              )}
            </div>
            {a.dismissible && (
              <Button
                size="icon"
                variant="ghost"
                className="size-8 shrink-0"
                aria-label={t("client_announcements.dismiss")}
                data-testid="client-announcement-dismiss"
                onClick={() => setDismissed(dismissAnnouncement(a.id))}
              >
                <XIcon aria-hidden />
              </Button>
            )}
          </output>
        );
      })}
    </div>
  );
}
  pruneDismissed,
  // Prune while deriving visible rows — avoid setState-in-effect cascading renders.
  const items = useMemo(() => {
    const active = q.data?.items ?? [];
    const tokens = active.length ? pruneDismissed(active) : dismissed;
    return visibleAnnouncements(active, tokens);
  }, [q.data?.items, dismissed]);
                onClick={() => setDismissed(dismissAnnouncement(a))}
