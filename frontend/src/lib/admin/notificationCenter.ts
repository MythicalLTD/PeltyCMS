/** Admin notification center: activity feed + unread badges. */

export const NOTIF_KINDS = ["order", "ticket", "cancellation"] as const;
export type NotifKind = (typeof NOTIF_KINDS)[number];

export interface NotifBadges {
  orders: number;
  tickets: number;
  cancellations: number;
  total: number;
}

export interface NotifItem {
  kind: NotifKind | string;
  entity_id: string;
  title: string;
  summary: string;
  href: string;
  unread: boolean;
  created_at: string;
}

export interface NotifFeed {
  items: NotifItem[];
  badges: NotifBadges;
}

export const emptyBadges = (): NotifBadges => ({
  orders: 0,
  tickets: 0,
  cancellations: 0,
  total: 0,
});

/** Cap shown on the header badge (WHMCS-style 9+). */
export function badgeLabel(n: number): string {
  if (n <= 0) return "";
  return n > 9 ? "9+" : String(n);
}

export function isNotifKind(k: string): k is NotifKind {
  return (NOTIF_KINDS as readonly string[]).includes(k);
}

/** Href for a feed row (falls back by kind if the API omits one). */
export function itemHref(item: Pick<NotifItem, "kind" | "entity_id" | "href">): string {
  if (item.href?.startsWith("/")) return item.href;
  switch (item.kind) {
    case "order": return `/admin/orders/${item.entity_id}`;
    case "ticket": return `/admin/tickets/${item.entity_id}`;
    case "cancellation": return "/admin/cancellations";
    default: return "/admin/notification-center";
  }
}

/** Unread rows first, then newest. */
export function sortFeed(items: NotifItem[]): NotifItem[] {
  return [...items].toSorted((a, b) => {
    if (a.unread !== b.unread) return a.unread ? -1 : 1;
    return Date.parse(b.created_at) - Date.parse(a.created_at);
  });
}

export function kindBadgeVariant(kind: string): "default" | "secondary" | "outline" | "destructive" {
  if (kind === "cancellation") return "destructive";
  if (kind === "ticket") return "secondary";
  return "outline";
}
export interface NotifFilters {
  kind: NotifKind | "";
  limit?: number;
export const EMPTY_FILTERS: NotifFilters = { kind: "", unread: false };
/** Parse `?kind=` from the URL; unknown values become "". */
export function parseKindParam(v: string | null | undefined): NotifKind | "" {
  const k = (v ?? "").trim();
  return isNotifKind(k) ? k : "";
/** Query string for feed filters (blank fields dropped). */
export function feedQuery(f: Partial<NotifFilters>): string {
  const q = new URLSearchParams();
  if (f.kind && isNotifKind(f.kind)) q.set("kind", f.kind);
  if (f.unread) q.set("unread", "true");
  if (f.limit != null && f.limit > 0) q.set("limit", String(f.limit));
  return q.toString();
/** API path for the feed with optional kind/unread/limit. */
export function feedPath(f: Partial<NotifFilters> = {}): string {
  const s = feedQuery(f);
  return s ? `/admin/notification-center?${s}` : "/admin/notification-center";
/** Client-side filter (mirrors API) for optimistic UI / tests. */
export function filterFeed(items: NotifItem[], f: Partial<NotifFilters>): NotifItem[] {
  return items.filter((item) => {
    if (f.kind && item.kind !== f.kind) return false;
    if (f.unread && !item.unread) return false;
    return true;
/** API + bell/widget require `todos.manage` (same as todos / noticeboard). */
export function canUseNotificationCenter(perms: string[] | undefined): boolean {
  return perms?.includes("todos.manage") === true;
    case "cancellation": return "/admin/cancellations?status=pending";
