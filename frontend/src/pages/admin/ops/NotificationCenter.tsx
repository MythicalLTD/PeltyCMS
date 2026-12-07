import { Link } from "react-router";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { BellRingingIcon, CheckIcon, LifebuoyIcon, ProhibitIcon, ShoppingCartIcon } from "@phosphor-icons/react";
import { toast } from "sonner";
import { PageHeader } from "@/components/PageHeader";
import { EmptyState } from "@/components/EmptyState";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Card, CardContent, CardHeader, CardTitle } from "@/components/ui/card";
import { Skeleton } from "@/components/ui/skeleton";
import { Stat } from "@/components/Stat";
import { api, ApiError } from "@/lib/api";
import {
  itemHref,
  kindBadgeVariant,
  sortFeed,
  type NotifBadges,
  type NotifFeed,
  type NotifItem,
  type NotifKind,
} from "@/lib/admin/notificationCenter";
import { badgesKey, feedKey } from "@/components/admin/NotificationCenter";
import { formatDateTime } from "@/lib/format";
import { useI18n } from "@/lib/i18n";

function toastFail(e: unknown) {
  toast.error(e instanceof ApiError ? e.message : String(e));
}

/** Full-page WHMCS-style notification center / activity feed. */
export function AdminNotificationCenterPage() {
  const { t, tCode, lang } = useI18n();
  const qc = useQueryClient();
  const q = useQuery({
    queryKey: feedKey,
    queryFn: () => api<NotifFeed>("/admin/notification-center?limit=80"),
    refetchInterval: 30_000,
  });

  const refresh = () => {
    void qc.invalidateQueries({ queryKey: badgesKey });
    void qc.invalidateQueries({ queryKey: feedKey });
  };

  const markOne = useMutation({
    mutationFn: (item: NotifItem) =>
      api<{ badges: NotifBadges }>("/admin/notification-center/read", {
        method: "POST",
        body: { kind: item.kind, entity_id: item.entity_id },
      }),
    onSuccess: refresh,
    onError: toastFail,
  });

  const markAll = useMutation({
    mutationFn: (kind?: NotifKind) =>
      api<{ badges: NotifBadges }>("/admin/notification-center/read-all", {
        method: "POST",
        body: kind ? { kind } : {},
      }),
    onSuccess: () => { refresh(); toast.success(t("notif_center.marked")); },
    onError: toastFail,
  });

  const badges = q.data?.badges;
  const items = sortFeed(q.data?.items ?? []);

  return (
    <div className="flex flex-col gap-6">
      <PageHeader
        title={t("notif_center.title")}
        description={t("notif_center.description")}
        actions={
          <Button disabled={!badges?.total || markAll.isPending} onClick={() => markAll.mutate(undefined)} data-testid="notif-center-mark-all">
            <CheckIcon aria-hidden />{t("notif_center.mark_all")}
          </Button>
        }
      />
      {!badges ? (
        <Skeleton className="h-24" />
      ) : (
        <div className="grid gap-3 *:min-w-0 sm:grid-cols-3">
          <Stat icon={ShoppingCartIcon} label={t("notif_center.kind.order")} value={String(badges.orders)} to="/admin/orders" tone={badges.orders ? "warning" : "primary"} />
          <Stat icon={LifebuoyIcon} label={t("notif_center.kind.ticket")} value={String(badges.tickets)} to="/admin/tickets" tone={badges.tickets ? "warning" : "primary"} />
          <Stat icon={ProhibitIcon} label={t("notif_center.kind.cancellation")} value={String(badges.cancellations)} to="/admin/cancellations" tone={badges.cancellations ? "danger" : "primary"} />
        </div>
      )}
      <Card>
        <CardHeader className="flex flex-row flex-wrap items-center justify-between gap-2">
          <CardTitle>{t("notif_center.feed")}</CardTitle>
          <div className="flex flex-wrap gap-1">
            {(["order", "ticket", "cancellation"] as const).map((k) => (
              <Button key={k} size="sm" variant="outline" disabled={markAll.isPending} onClick={() => markAll.mutate(k)}>
                {t("notif_center.mark_kind", { kind: tCode(`notif_center.kind.${k}`) })}
              </Button>
            ))}
          </div>
        </CardHeader>
        <CardContent>
          {!q.data ? (
            <Skeleton className="h-40" />
          ) : items.length === 0 ? (
            <EmptyState icon={BellRingingIcon} title={t("notif_center.empty")} />
          ) : (
            <ul className="flex flex-col divide-y" data-testid="notif-center-feed">
              {items.map((item) => (
                <li key={`${item.kind}:${item.entity_id}`} className={`flex flex-col gap-2 py-3 sm:flex-row sm:items-center ${item.unread ? "" : "opacity-70"}`}>
                  <div className="flex min-w-0 flex-1 flex-col gap-1">
                    <div className="flex flex-wrap items-center gap-2">
                      <Badge variant={kindBadgeVariant(item.kind)}>{tCode(`notif_center.kind.${item.kind}`)}</Badge>
                      {item.unread && <Badge>{t("notif_center.unread")}</Badge>}
                      <Link to={itemHref(item)} className="min-w-0 truncate font-medium hover:underline">{item.title}</Link>
                    </div>
                    <div className="flex flex-wrap gap-2 text-xs text-muted-foreground">
                      <span className="truncate">{item.summary}</span>
                      <time>{formatDateTime(item.created_at, lang)}</time>
                    </div>
                  </div>
                  <div className="flex shrink-0 gap-2">
                    <Button asChild size="sm" variant="outline"><Link to={itemHref(item)}>{t("common.open")}</Link></Button>
                    {item.unread && (
                      <Button size="sm" variant="ghost" disabled={markOne.isPending} onClick={() => markOne.mutate(item)} data-testid="notif-mark-one">
                        <CheckIcon aria-hidden />{t("notif_center.mark_read")}
                      </Button>
                    )}
                  </div>
                </li>
              ))}
            </ul>
          )}
        </CardContent>
      </Card>
    </div>
  );
}

/** Dashboard widget mirroring TodosCard / HealthWidget patterns. */
export function NotificationCenterWidget() {
  const { t } = useI18n();
  const q = useQuery({
    queryKey: badgesKey,
    queryFn: () => api<{ badges: NotifBadges }>("/admin/notification-center/badges").then((r) => r.badges),
    refetchInterval: 60_000,
    retry: false,
  });
  return (
    <Card className="h-full">
      <CardHeader><CardTitle>{t("ops.widget.notifications")}</CardTitle></CardHeader>
      <CardContent className="flex flex-col gap-2">
        {!q.data ? <Skeleton className="h-10" /> : (
          <p className="text-sm text-muted-foreground">
            {t("notif_center.unread_summary", {
              orders: String(q.data.orders),
              tickets: String(q.data.tickets),
              cancellations: String(q.data.cancellations),
            })}
          </p>
        )}
        <Button asChild variant="link" className="self-start px-0"><Link to="/admin/notification-center">{t("common.view_all")}</Link></Button>
      </CardContent>
    </Card>
  );
}
import { Link, useSearchParams } from "react-router";
import { BellRingingIcon, CheckIcon, FunnelXIcon, LifebuoyIcon, ProhibitIcon, ShoppingCartIcon } from "@phosphor-icons/react";
import { Checkbox } from "@/components/ui/checkbox";
  feedPath,
  feedQuery,
  isNotifKind,
  parseKindParam,
  NOTIF_KINDS,
  const [params, setParams] = useSearchParams();
  const kind = parseKindParam(params.get("kind"));
  const unreadOnly = params.get("unread") === "true" || params.get("unread") === "1";
  const qs = feedQuery({ kind, unread: unreadOnly, limit: 80 });
  const setFilter = (patch: { kind?: NotifKind | ""; unread?: boolean }) => {
    const next = new URLSearchParams(params);
    const nextKind = patch.kind !== undefined ? patch.kind : kind;
    const nextUnread = patch.unread !== undefined ? patch.unread : unreadOnly;
    if (nextKind) next.set("kind", nextKind);
    else next.delete("kind");
    if (nextUnread) next.set("unread", "true");
    else next.delete("unread");
    setParams(next, { replace: true });
    queryKey: [...feedKey, qs],
    queryFn: () => api<NotifFeed>(feedPath({ kind, unread: unreadOnly, limit: 80 })),
    mutationFn: (k?: NotifKind) =>
        body: k ? { kind: k } : {},
  const openItem = (item: NotifItem) => {
    if (item.unread) markOne.mutate(item);
  const filtered = Boolean(kind || unreadOnly);
  const activeKindForMark = kind && isNotifKind(kind) ? kind : undefined;
          <Button
            disabled={!badges?.total || markAll.isPending}
            onClick={() => markAll.mutate(activeKindForMark)}
            data-testid="notif-center-mark-all"
          >
            <CheckIcon aria-hidden />
            {activeKindForMark
              ? t("notif_center.mark_kind", { kind: tCode(`notif_center.kind.${activeKindForMark}`) })
              : t("notif_center.mark_all")}
          <Stat
            icon={ShoppingCartIcon}
            label={t("notif_center.kind.order")}
            value={String(badges.orders)}
            to="/admin/notification-center?kind=order"
            tone={badges.orders ? "warning" : "primary"}
          />
          <Stat
            icon={LifebuoyIcon}
            label={t("notif_center.kind.ticket")}
            value={String(badges.tickets)}
            to="/admin/notification-center?kind=ticket"
            tone={badges.tickets ? "warning" : "primary"}
          />
          <Stat
            icon={ProhibitIcon}
            label={t("notif_center.kind.cancellation")}
            value={String(badges.cancellations)}
            to="/admin/notification-center?kind=cancellation"
            tone={badges.cancellations ? "danger" : "primary"}
          />
          <div className="flex flex-wrap items-center gap-2">
            <div className="flex flex-wrap gap-1" role="group" aria-label={t("notif_center.feed")}>
              <Button
                size="sm"
                variant={kind === "" ? "default" : "outline"}
                onClick={() => setFilter({ kind: "" })}
                data-testid="notif-filter-all"
              >
                {t("notif_center.filter_all")}
              {NOTIF_KINDS.map((k) => (
                <Button
                  key={k}
                  size="sm"
                  variant={kind === k ? "default" : "outline"}
                  onClick={() => setFilter({ kind: k })}
                  data-testid={`notif-filter-${k}`}
                >
                  {tCode(`notif_center.kind.${k}`)}
                </Button>
            </div>
            <label className="flex min-h-9 items-center gap-2 text-sm">
              <Checkbox
                checked={unreadOnly}
                onCheckedChange={(v) => setFilter({ unread: v === true })}
                data-testid="notif-filter-unread"
              />
              {t("notif_center.filter_unread")}
            </label>
            {filtered && (
              <Button
                type="button"
                size="sm"
                variant="ghost"
                onClick={() => setFilter({ kind: "", unread: false })}
                data-testid="notif-clear-filters"
              >
                <FunnelXIcon aria-hidden />
                {t("notif_center.clear_filters")}
            )}
            <EmptyState
              icon={BellRingingIcon}
              title={filtered ? t("notif_center.empty_filtered") : t("notif_center.empty")}
            />
                <li
                  key={`${item.kind}:${item.entity_id}`}
                  className={`flex flex-col gap-2 py-3 sm:flex-row sm:items-center ${item.unread ? "" : "opacity-70"}`}
                >
                      <Link
                        to={itemHref(item)}
                        className="min-w-0 truncate font-medium hover:underline"
                        onClick={() => openItem(item)}
                      >
                        {item.title}
                      </Link>
                    <Button asChild size="sm" variant="outline">
                      <Link to={itemHref(item)} onClick={() => openItem(item)}>{t("common.open")}</Link>
                    </Button>
                      <Button
                        size="sm"
                        variant="ghost"
                        disabled={markOne.isPending}
                        onClick={() => markOne.mutate(item)}
                        data-testid="notif-mark-one"
                      >
                        <CheckIcon aria-hidden />
                        {t("notif_center.mark_read")}
        <Button asChild variant="link" className="self-start px-0">
          <Link to="/admin/notification-center">{t("common.view_all")}</Link>
        </Button>
  canUseNotificationCenter,
import { useMe } from "@/lib/auth";
  const { data: me } = useMe();
  if (!canUseNotificationCenter(me?.permissions)) return null;
  return <NotificationCenterWidgetInner />;
function NotificationCenterWidgetInner() {
