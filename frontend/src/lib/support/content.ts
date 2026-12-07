export interface KbCategory { id: string; slug: string; name: string; description: string; sort_order: number; article_count: number }
export interface KbArticle {
  id: string; category_id: string; slug: string; title: string; body: string; locale: string | null;
  is_published: boolean; views: number; helpful_yes: number; helpful_no: number; updated_at: string;
}
export interface KbListItem { id: string; category_id: string; slug: string; title: string; excerpt: string; views: number; updated_at: string }
export interface Announcement { id: string; title: string; body: string; locale: string | null; is_published: boolean; published_at: string }

export type HighlightPart = { text: string; match: boolean };

/** Split alphanumeric query tokens (same spirit as the API tsquery). */
export function searchTokens(q: string): string[] {
  const seen = new Set<string>();
  const out: string[] = [];
  for (const raw of q.split(/[^0-9A-Za-z]+/)) {
    const t = raw.toLowerCase();
    if (t.length < 2 || seen.has(t)) continue;
    seen.add(t);
    out.push(t);
    if (out.length >= 8) break;
  }
  return out;
}

/**
 * Case-insensitive highlight segments for title/excerpt. Returns plain parts
 * (no HTML) so the UI can wrap matches in `<mark>` safely.
 */
export function highlightMatches(text: string, q: string): HighlightPart[] {
  const tokens = searchTokens(q);
  if (!text || tokens.length === 0) return text ? [{ text, match: false }] : [];
  const lower = text.toLowerCase();
  const parts: HighlightPart[] = [];
  let i = 0;
  while (i < text.length) {
    let best = -1;
    let bestLen = 0;
    for (const t of tokens) {
      const at = lower.indexOf(t, i);
      if (at < 0) continue;
      if (best < 0 || at < best || (at === best && t.length > bestLen)) {
        best = at;
        bestLen = t.length;
      }
    }
    if (best < 0) {
      parts.push({ text: text.slice(i), match: false });
      break;
    }
    if (best > i) parts.push({ text: text.slice(i, best), match: false });
    parts.push({ text: text.slice(best, best + bestLen), match: true });
    i = best + bestLen;
  }
  return parts;
}

/** Popular strip on KB home (no search query). Category filter is fine. */
export function showPopularHome(q: string, popular: KbListItem[] | undefined) {
  return !q.trim() && (popular?.length ?? 0) > 0;
}

/** Drop popular rows from the main grid while the home strip is visible. */
export function articlesForGrid(articles: KbListItem[] | undefined, popular: KbListItem[] | undefined, homeStrip: boolean) {
  const rows = articles ?? [];
  if (!homeStrip) return rows;
  const pinned = new Set((popular ?? []).map((a) => a.id));
  return rows.filter((a) => !pinned.has(a.id));
}

/** Empty-search / empty-category suggestions from popular articles. */
export function emptySearchSuggestions(q: string, category: string | null, articles: KbListItem[] | undefined, popular: KbListItem[] | undefined) {
  if ((articles?.length ?? 0) > 0) return [];
  if (!q.trim() && !category) return [];
  return popular ?? [];
}

/** Read initial category UUID from `?category=` (ignore junk). */
export function categoryFromSearch(search: string): string | null {
  const raw = new URLSearchParams(search).get("category")?.trim() ?? "";
  return /^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/i.test(raw) ? raw.toLowerCase() : null;
}

/** Keep `q` / `category` in the address bar so share/back works. */
export function kbSearchPath(q: string, category: string | null): string {
  const p = new URLSearchParams();
  const query = q.trim().slice(0, 200);
  if (query) p.set("q", query);
  if (category) p.set("category", category);
  const s = p.toString();
  return s ? `/kb?${s}` : "/kb";
}
