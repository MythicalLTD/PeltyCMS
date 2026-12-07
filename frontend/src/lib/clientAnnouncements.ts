/** Timed client-area announcement banners (WHMCS-style). */

export type AnnouncementTone = "info" | "success" | "warning" | "danger";

export interface ClientAnnouncement {
  id: string;
  title: string;
  body: string;
  tone: AnnouncementTone;
  link_url: string;
  starts_at: string;
  ends_at: string;
  enabled: boolean;
  dismissible: boolean;
  sort_order: number;
  created_at: string;
  updated_at: string;
}

export type ClientAnnouncementStatus = "running" | "scheduled" | "ended" | "off";

const DISMISS_KEY = "pelty_client_announcement_dismissed";

/** Window status for the admin list. */
export function announcementStatus(a: Pick<ClientAnnouncement, "enabled" | "starts_at" | "ends_at">, now = Date.now()): ClientAnnouncementStatus {
  if (!a.enabled) return "off";
  if (Date.parse(a.ends_at) <= now) return "ended";
  return Date.parse(a.starts_at) > now ? "scheduled" : "running";
}

/** Active + not dismissed banners for the client shell. */
export function visibleAnnouncements(items: ClientAnnouncement[], dismissed: string[], now = Date.now()): ClientAnnouncement[] {
  const skip = new Set(dismissed);
  return items.filter((a) => announcementStatus(a, now) === "running" && !(a.dismissible && skip.has(a.id)));
}

export function readDismissed(store: Pick<Storage, "getItem"> = localStorage): string[] {
  try {
    const raw = store.getItem(DISMISS_KEY);
    if (!raw) return [];
    const parsed = JSON.parse(raw) as unknown;
    return Array.isArray(parsed) ? parsed.filter((x): x is string => typeof x === "string") : [];
  } catch {
    return [];
  }
}

export function dismissAnnouncement(id: string, store: Pick<Storage, "getItem" | "setItem"> = localStorage): string[] {
  const next = [...new Set([...readDismissed(store), id])];
  store.setItem(DISMISS_KEY, JSON.stringify(next));
  return next;
}

const pad2 = (n: number) => String(n).padStart(2, "0");

/** Datetime-local value ↔ RFC 3339 (browser local time). */
export function toLocalInput(iso: string): string {
  const d = new Date(iso);
  return `${d.getFullYear()}-${pad2(d.getMonth() + 1)}-${pad2(d.getDate())}T${pad2(d.getHours())}:${pad2(d.getMinutes())}`;
}
export function fromLocalInput(v: string): string {
  return new Date(v).toISOString();
}

export function formValid(f: { title: string; body: string; tone: string; starts: string; ends: string }): boolean {
  return f.title.trim().length > 0 && f.title.trim().length <= 200
    && f.body.trim().length > 0 && f.body.trim().length <= 5000
    && ["info", "success", "warning", "danger"].includes(f.tone)
    && !!f.starts && !!f.ends && new Date(f.ends) > new Date(f.starts);
}
/** Stable dismiss token: id + updated_at so edits re-show the banner. */
export function dismissToken(a: Pick<ClientAnnouncement, "id" | "updated_at">): string {
  return `${a.id}:${a.updated_at}`;
  return items.filter((a) => announcementStatus(a, now) === "running" && !(a.dismissible && skip.has(dismissToken(a))));
export function dismissAnnouncement(a: Pick<ClientAnnouncement, "id" | "updated_at">, store: Pick<Storage, "getItem" | "setItem"> = localStorage): string[] {
  const next = [...new Set([...readDismissed(store), dismissToken(a)])];
/** Drop dismiss tokens that no longer match a live (or known) announcement. */
export function pruneDismissed(
  keep: Iterable<Pick<ClientAnnouncement, "id" | "updated_at">>,
  store: Pick<Storage, "getItem" | "setItem"> = localStorage,
): string[] {
  const allowed = new Set([...keep].map(dismissToken));
  const next = readDismissed(store).filter((t) => allowed.has(t));
/** Filter admin rows by status (or show all). */
export function filterByStatus(
  items: ClientAnnouncement[],
  status: ClientAnnouncementStatus | "all",
  now = Date.now(),
): ClientAnnouncement[] {
  if (status === "all") return items;
  return items.filter((a) => announcementStatus(a, now) === status);
