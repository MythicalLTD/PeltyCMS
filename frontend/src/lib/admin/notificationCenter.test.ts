import { describe, expect, it } from "vitest";
import { badgeLabel, emptyBadges, isNotifKind, itemHref, kindBadgeVariant, sortFeed, type NotifItem } from "./notificationCenter";

describe("notification center helpers", () => {
  it("formats badge labels", () => {
    expect(badgeLabel(0)).toBe("");
    expect(badgeLabel(3)).toBe("3");
    expect(badgeLabel(9)).toBe("9");
    expect(badgeLabel(10)).toBe("9+");
  });

  it("validates kinds and hrefs", () => {
    expect(isNotifKind("order")).toBe(true);
    expect(isNotifKind("invoice")).toBe(false);
    expect(itemHref({ kind: "order", entity_id: "a", href: "/admin/orders/a" })).toBe("/admin/orders/a");
    expect(itemHref({ kind: "ticket", entity_id: "t", href: "" })).toBe("/admin/tickets/t");
    expect(itemHref({ kind: "cancellation", entity_id: "c", href: "" })).toBe("/admin/cancellations");
  });

  it("sorts unread first then by time", () => {
    const items: NotifItem[] = [
      { kind: "order", entity_id: "1", title: "a", summary: "", href: "/", unread: false, created_at: "2026-01-02T00:00:00Z" },
      { kind: "ticket", entity_id: "2", title: "b", summary: "", href: "/", unread: true, created_at: "2026-01-01T00:00:00Z" },
      { kind: "order", entity_id: "3", title: "c", summary: "", href: "/", unread: true, created_at: "2026-01-03T00:00:00Z" },
    ];
    expect(sortFeed(items).map((x) => x.entity_id)).toEqual(["3", "2", "1"]);
  });

  it("picks badge variants like webhook status chips", () => {
    expect(kindBadgeVariant("cancellation")).toBe("destructive");
    expect(kindBadgeVariant("ticket")).toBe("secondary");
    expect(kindBadgeVariant("order")).toBe("outline");
    expect(emptyBadges().total).toBe(0);
  });
});
import {
  badgeLabel,
  emptyBadges,
  feedPath,
  feedQuery,
  filterFeed,
  isNotifKind,
  itemHref,
  kindBadgeVariant,
  parseKindParam,
  sortFeed,
  type NotifItem,
} from "./notificationCenter";
const sample: NotifItem[] = [
  { kind: "order", entity_id: "1", title: "a", summary: "", href: "/", unread: false, created_at: "2026-01-02T00:00:00Z" },
  { kind: "ticket", entity_id: "2", title: "b", summary: "", href: "/", unread: true, created_at: "2026-01-01T00:00:00Z" },
  { kind: "order", entity_id: "3", title: "c", summary: "", href: "/", unread: true, created_at: "2026-01-03T00:00:00Z" },
  { kind: "cancellation", entity_id: "4", title: "d", summary: "", href: "/", unread: true, created_at: "2026-01-04T00:00:00Z" },
];
    expect(parseKindParam("ticket")).toBe("ticket");
    expect(parseKindParam("invoice")).toBe("");
    expect(parseKindParam(null)).toBe("");
  it("builds feed query paths", () => {
    expect(feedQuery({})).toBe("");
    expect(feedQuery({ kind: "", unread: false })).toBe("");
    expect(feedPath({ limit: 12 })).toBe("/admin/notification-center?limit=12");
    expect(feedPath({ kind: "order", unread: true, limit: 80 })).toBe(
      "/admin/notification-center?kind=order&unread=true&limit=80",
    );
  it("filters by kind and unread", () => {
    expect(filterFeed(sample, { kind: "order" }).map((x) => x.entity_id)).toEqual(["1", "3"]);
    expect(filterFeed(sample, { unread: true }).map((x) => x.entity_id)).toEqual(["2", "3", "4"]);
    expect(filterFeed(sample, { kind: "ticket", unread: true }).map((x) => x.entity_id)).toEqual(["2"]);
    expect(sortFeed(sample).map((x) => x.entity_id)).toEqual(["4", "3", "2", "1"]);
  canUseNotificationCenter,
    expect(itemHref({ kind: "cancellation", entity_id: "c", href: "" })).toBe("/admin/cancellations?status=pending");
    expect(canUseNotificationCenter(["admin.access", "todos.manage"])).toBe(true);
    expect(canUseNotificationCenter(["admin.access"])).toBe(false);
