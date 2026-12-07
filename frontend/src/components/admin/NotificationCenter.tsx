import { useState } from "react";
import { Link } from "react-router";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { BellIcon, CheckIcon } from "@phosphor-icons/react";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Popover, PopoverContent, PopoverTrigger } from "@/components/ui/popover";
import { Skeleton } from "@/components/ui/skeleton";
import { api } from "@/lib/api";
import {
  badgeLabel,
  itemHref,
  kindBadgeVariant,
  sortFeed,
  type NotifBadges,
  type NotifFeed,
  type NotifItem,
} from "@/lib/admin/notificationCenter";
import { formatDateTime } from "@/lib/format";
import { useI18n } from "@/lib/i18n";

export const badgesKey = ["admin", "notification-center", "badges"] as const;
export const feedKey = ["admin", "notification-center", "feed"] as const;

function useBadges() {
  return useQuery({
    queryKey: badgesKey,
    queryFn: () => api<{ badges: NotifBadges }>("/admin/notification-center/badges").then((r) => r.badges),
    refetchInterval: 60_000,
    retry: false,
  });
}

function useFeed(enabled: boolean) {
  return useQuery({
    queryKey: feedKey,
    queryFn: () => api<NotifFeed>("/admin/notification-center?limit=12"),
    enabled,
    refetchInterval: enabled ? 30_000 : false,
  });
}

function KindChip({ kind }: { kind: string }) {
  const { tCode } = useI18n();
  return <Badge variant={kindBadgeVariant(kind)}>{tCode(`notif_center.kind.${kind}`)}</Badge>;
}

function FeedRows({ items, onRead }: { items: NotifItem[]; onRead: (item: NotifItem) => void }) {
  const { t, lang } = useI18n();
  if (items.length === 0) {
    return <p className="px-3 py-6 text-center text-sm text-muted-foreground">{t("notif_center.empty")}</p>;
  }
  return (
    <ul className="flex max-h-80 flex-col divide-y overflow-y-auto">
      {items.map((item) => (
        <li key={`${item.kind}:${item.entity_id}`}>
          <Link
            to={itemHref(item)}
            className={`flex flex-col gap-1 px-3 py-2.5 text-sm hover:bg-accent/50 ${item.unread ? "bg-primary/5" : ""}`}
            data-testid="notif-item"
            data-unread={item.unread ? "1" : "0"}
            onClick={() => { if (item.unread) onRead(item); }}
          >
            <span className="flex items-center gap-2">
              <KindChip kind={item.kind} />
              {item.unread && <span className="size-1.5 shrink-0 rounded-full bg-primary" aria-hidden />}
              <span className="min-w-0 flex-1 truncate font-medium">{item.title}</span>
            </span>
            <span className="flex items-center justify-between gap-2 text-xs text-muted-foreground">
              <span className="truncate">{item.summary}</span>
              <time className="shrink-0">{formatDateTime(item.created_at, lang)}</time>
            </span>
          </Link>
        </li>
      ))}
    </ul>
  );
}

/** Compact header bell with unread badge and a quick activity popover. */
export function AdminNotificationBell() {
  const { t } = useI18n();
  const qc = useQueryClient();
  const badges = useBadges();
  const [open, setOpen] = useState(false);
  const feed = useFeed(open);
  const total = badges.data?.total ?? 0;
  const label = badgeLabel(total);

  const invalidate = () => {
    void qc.invalidateQueries({ queryKey: badgesKey });
    void qc.invalidateQueries({ queryKey: feedKey });
  };

  const markOne = useMutation({
    mutationFn: (item: NotifItem) =>
      api<{ badges: NotifBadges }>("/admin/notification-center/read", {
        method: "POST",
        body: { kind: item.kind, entity_id: item.entity_id },
      }),
    onSuccess: (r) => {
      qc.setQueryData(badgesKey, r.badges);
      invalidate();
    },
  });

  const markAll = useMutation({
    mutationFn: () => api<{ badges: NotifBadges }>("/admin/notification-center/read-all", { method: "POST", body: {} }),
    onSuccess: (r) => {
      qc.setQueryData(badgesKey, r.badges);
      invalidate();
    },
  });

  const items = sortFeed(feed.data?.items ?? []).slice(0, 8);

  return (
    <Popover open={open} onOpenChange={setOpen}>
      <PopoverTrigger asChild>
        <Button
          variant="ghost"
          size="icon"
          className="relative size-11 md:size-9"
          aria-label={t("notif_center.bell")}
          data-testid="admin-notif-bell"
        >
          <BellIcon aria-hidden weight={total > 0 ? "fill" : "regular"} />
          {label && (
            <Badge
              variant="destructive"
              className="absolute -top-0.5 -right-0.5 h-4 min-w-4 justify-center px-1 text-[10px] leading-none"
              data-testid="admin-notif-badge"
            >
              {label}
            </Badge>
          )}
        </Button>
      </PopoverTrigger>
      <PopoverContent align="end" className="w-96 p-0" data-testid="admin-notif-popover">
        <div className="flex items-center justify-between gap-2 border-b px-3 py-2">
          <div className="min-w-0">
            <p className="truncate text-sm font-medium">{t("notif_center.title")}</p>
            <p className="text-xs text-muted-foreground">
              {t("notif_center.unread_summary", {
                orders: String(badges.data?.orders ?? 0),
                tickets: String(badges.data?.tickets ?? 0),
                cancellations: String(badges.data?.cancellations ?? 0),
              })}
            </p>
          </div>
          <Button
            size="sm"
            variant="outline"
            disabled={total === 0 || markAll.isPending}
            onClick={() => markAll.mutate()}
            data-testid="admin-notif-mark-all"
          >
            <CheckIcon aria-hidden />
            {t("notif_center.mark_all")}
          </Button>
        </div>
        {!feed.data ? (
          <div className="p-3"><Skeleton className="h-24" /></div>
        ) : (
          <FeedRows items={items} onRead={(i) => markOne.mutate(i)} />
        )}
        <div className="border-t p-2">
          <Button asChild variant="ghost" size="sm" className="w-full" onClick={() => setOpen(false)}>
            <Link to="/admin/notification-center">{t("notif_center.view_all")}</Link>
          </Button>
        </div>
      </PopoverContent>
    </Popover>
  );
}
  feedPath,
    queryKey: [...feedKey, "bell"],
    queryFn: () => api<NotifFeed>(feedPath({ limit: 12 })),
  canUseNotificationCenter,
import { useMe } from "@/lib/auth";
function useBadges(enabled: boolean) {
    refetchInterval: enabled ? 60_000 : false,
  const { data: me } = useMe();
  if (!canUseNotificationCenter(me?.permissions)) return null;
  return <AdminNotificationBellInner />;
function AdminNotificationBellInner() {
  const badges = useBadges(true);
