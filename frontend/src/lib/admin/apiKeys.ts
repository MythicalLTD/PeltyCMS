/** Helpers for personal / admin API key scope pickers. */

/** Split a textarea of IPs / CIDR ranges (newline, comma or space separated). */
export function parseIpList(text: string): string[] {
  return text.split(/[\s,]+/).map((x) => x.trim()).filter(Boolean);
}

/** Resource prefix of a permission (`customers.manage` → `customers`). */
export function scopeGroup(scope: string): string {
  const i = scope.indexOf(".");
  return i > 0 ? scope.slice(0, i) : scope;
}

/** Group available scopes by resource, groups sorted. */
export function groupScopes(scopes: string[]): [string, string[]][] {
  const m = new Map<string, string[]>();
  for (const s of scopes) {
    const g = scopeGroup(s);
    m.set(g, [...(m.get(g) ?? []), s]);
  }
  for (const list of m.values()) list.sort();
  return [...m.entries()].toSorted(([a], [b]) => a.localeCompare(b));
}

/** Case-insensitive substring filter over permission names. */
export function filterScopes(scopes: string[], q: string): string[] {
  const t = q.trim().toLowerCase();
  if (!t) return scopes;
  return scopes.filter((s) => s.toLowerCase().includes(t));
}

/** Toggle one scope in a selection (sorted, deduped). */
export function toggleScope(sel: string[], scope: string, on: boolean): string[] {
  const next = on ? [...sel, scope] : sel.filter((x) => x !== scope);
  return [...new Set(next)].toSorted();
}

/** Select every scope in `available`, or clear when already all selected. */
export function toggleAllScopes(sel: string[], available: string[]): string[] {
  if (available.length && available.every((s) => sel.includes(s))) return [];
  return [...available].toSorted();
}

/** Select every `.read` (and bare `*.access`) permission from `available`. */
export function selectReadScopes(available: string[]): string[] {
  return available
    .filter((s) => s.endsWith(".read") || s.endsWith(".access"))
    .toSorted();
}
