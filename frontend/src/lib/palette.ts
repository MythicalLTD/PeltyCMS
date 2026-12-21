import type { NavScope } from "@/lib/navRegistry";
import { searchHref, type SearchGroup } from "@/lib/admin/adminTools";
import { formatMoney, invoiceLabel } from "@/lib/billing/billing";
import type { TranslationKey } from "@/lib/i18n-core";

/** `kind` is the record type, for its icon. Entries saved by older versions have none. */
export interface Recent { href: string; title: string; kind?: string }

const KEY = (s: NavScope) => `pelty.palette.recent.${s}`;
const MAX = 6;

export function readRecents(scope: NavScope, store: Pick<Storage, "getItem"> = localStorage): Recent[] {
  try {
    const v = JSON.parse(store.getItem(KEY(scope)) ?? "[]") as unknown;
    return Array.isArray(v) ? v.filter((x): x is Recent => typeof x?.href === "string" && typeof x?.title === "string").slice(0, MAX) : [];
  } catch { return []; }
}

export function pushRecent(scope: NavScope, r: Recent, store: Pick<Storage, "getItem" | "setItem"> = localStorage): Recent[] {
  const next = [r, ...readRecents(scope, store).filter((x) => x.href !== r.href)].slice(0, MAX);
  try { store.setItem(KEY(scope), JSON.stringify(next)); } catch { /* private mode */ }
  return next;
}

export function clearRecents(scope: NavScope, store: Pick<Storage, "removeItem"> = localStorage): void {
  try { store.removeItem(KEY(scope)); } catch { /* private mode */ }
}

const fold = (s: string) => s.normalize("NFD").replace(/\p{M}/gu, "").toLowerCase();
const words = (q: string) => fold(q).split(/\s+/).filter(Boolean);

/** Diacritic-insensitive page match on title, category and description. Words may be spread over all three. */
export function matchPages<T extends { title: string; group: string; hint: string }>(pages: T[], q: string, limit = 8): T[] {
  const n = fold(q.trim());
  if (!n) return [];
  const score = (p: T) => {
    const [title, group, hint] = [fold(p.title), fold(p.group), fold(p.hint)];
    if (title.startsWith(n)) return 0;
    if (title.includes(n)) return 1;
    if (group.includes(n)) return 2;
    if (hint.includes(n)) return 3;
    return words(q).every((w) => `${title} ${group} ${hint}`.includes(w)) ? 4 : 9;
  };
  return pages.map((p) => [score(p), p] as const).filter(([s]) => s < 9).toSorted((a, b) => a[0] - b[0]).slice(0, limit).map(([, p]) => p);
}

/** Actions whose label or extra words hold every typed word, so "new client" finds "Add client". */
export function matchActions<T extends { label: string; words?: string }>(actions: T[], q: string): T[] {
  const typed = words(q);
  return actions.filter((a) => typed.every((w) => fold(`${a.label} ${a.words ?? ""}`).split(/\s+/).some((x) => x.startsWith(w))));
}

/** Splits `text` around the first place it contains `q`, or null when it does not. */
export function splitMatch(text: string, q: string): [string, string, string] | null {
  const needle = fold(q.trim().replace(/^#+/, ""));
  if (!needle) return null;
  // Folding can change the length ("ß", combined accents), so remember which character each folded one came from.
  const chars = [...text];
  const from: number[] = [];
  let folded = "";
  chars.forEach((c, i) => { for (const f of fold(c)) { folded += f; for (let k = 0; k < f.length; k++) from.push(i); } });
  const at = folded.indexOf(needle);
  if (at < 0) return null;
  const a = from[at]!;
  const b = from[at + needle.length - 1]! + 1;
  return [chars.slice(0, a).join(""), chars.slice(a, b).join(""), chars.slice(b).join("")];
}

/** Quick links for an empty query: primary pages not already in recents. */
export function suggestedPages<T extends { to: string; primary?: boolean }>(pages: T[], exclude: string[], limit = 6): T[] {
  return pages.filter((p) => p.primary && !exclude.includes(p.to)).slice(0, limit);
}

/** Record types in display order, with the staff permission each needs (same list as the server). */
const ADMIN_GROUPS: [SearchGroup, string][] = [
  ["customers", "customers"], ["invoices", "invoices"], ["services", "services"], ["tickets", "tickets"], ["domains", "services"],
  ["orders", "orders"], ["products", "catalog"], ["quotes", "quotes"], ["projects", "todos"],
];
const CLIENT_GROUPS = ["invoices", "services", "tickets", "domains", "quotes", "kb"];

/** Types this user can search. `permissions` is undefined while the account loads: the server decides anyway. */
export function resultGroups(scope: NavScope, permissions?: string[]): string[] {
  if (scope === "client") return CLIENT_GROUPS;
  return ADMIN_GROUPS.filter(([, res]) => !permissions || permissions.includes(`${res}.manage`) || permissions.includes(`${res}.read`)).map(([g]) => g);
}

export type Hit = Record<string, unknown> & { id: string };
const join = (...parts: string[]) => parts.filter(Boolean).join(" · ");
type Translate = (k: TranslationKey, v?: Record<string, string | number>) => string;

/** What a result row says: the record's own name or number, then who or what it is about. */
export function hitText(g: string, h: Hit, t: Translate, lang: string): { title: string; detail: string } {
  const s = (k: string) => (h[k] == null ? "" : String(h[k]));
  const total = h.total == null ? "" : formatMoney(s("total"), s("currency"), lang);
  switch (g) {
    case "customers": {
      const title = s("name") || s("organization") || s("email");
      return { title, detail: join(s("organization") === title ? "" : s("organization"), s("email") === title ? "" : s("email")) };
    }
    case "invoices": return { title: invoiceLabel({ id: h.id, number: s("number") || null, status: s("status") }, t), detail: join(total, s("customer")) };
    case "orders": return { title: `#${s("number")}`, detail: join(total, s("customer")) };
    case "services": return { title: s("product"), detail: s("customer") };
    case "tickets": return { title: s("subject"), detail: join(`#${s("number")}`, s("customer")) };
    case "domains": return { title: s("name"), detail: s("customer") };
    case "products": return { title: s("name"), detail: s("group_name") };
    case "quotes": return { title: s("number"), detail: join(s("subject"), s("customer")) };
    default: return { title: s("title"), detail: s("customer") };
  }
}

const STATUS_PREFIX: Record<string, string> = { domains: "domains.status", quotes: "quotes.status", projects: "project.status" };
/** Translation code of a hit's status. Tickets have their own badge: staff can add statuses. */
export const hitStatus = (g: string, status: string): string => `${STATUS_PREFIX[g] ?? "status"}.${status}`;

export function hitHref(scope: NavScope, g: string, h: Hit): string {
  if (scope === "admin") return searchHref(g as SearchGroup, h);
  switch (g) {
    case "invoices": return `/invoices/${h.id}`;
    case "services": return `/services/${h.id}`;
    case "tickets": return `/tickets/${h.id}`;
    case "domains": return `/domains/${h.id}`;
    case "quotes": return `/quotes/${h.id}`;
    case "kb": return `/kb/${encodeURIComponent(String(h.slug))}`;
    default: return "/dashboard";
  }
}
