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
