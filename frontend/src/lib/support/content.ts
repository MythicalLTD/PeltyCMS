export interface KbCategory { id: string; slug: string; name: string; description: string; sort_order: number; article_count: number }
export interface KbArticle {
  id: string; category_id: string; slug: string; title: string; body: string; locale: string | null;
  is_published: boolean; views: number; helpful_yes: number; helpful_no: number; updated_at: string;
}
export interface KbListItem { id: string; category_id: string; slug: string; title: string; excerpt: string; views: number; updated_at: string }
export interface Announcement { id: string; title: string; body: string; locale: string | null; is_published: boolean; published_at: string }

/** Coerce the category editor draft into the admin API body (`sort_order` is numeric). */
export function categoryPayload(d: { slug: string; name: string; description: string; sort_order: string | number }) {
  return { slug: d.slug, name: d.name, description: d.description, sort_order: Number(d.sort_order) || 0 };
}
  id: string; category_id: string; slug: string; title: string; body: string; meta_description: string; locale: string | null;
export const META_DESCRIPTION_MAX = 300;
/** Coerce the article editor draft into the admin API body. */
export function articlePayload(d: {
  category_id: string;
  slug: string;
  title: string;
  body: string;
  meta_description?: string;
  locale: string | boolean;
  is_published: string | boolean;
}) {
  const meta = String(d.meta_description ?? "").trim();
  return {
    category_id: d.category_id,
    slug: d.slug,
    title: d.title,
    body: d.body,
    meta_description: meta.slice(0, META_DESCRIPTION_MAX),
    locale: d.locale ? String(d.locale) : null,
    is_published: Boolean(d.is_published),
  };
/** Percent of “yes” votes, or `null` when nobody has voted yet. */
export function helpfulRate(yes: number, no: number): number | null {
  const total = Math.max(0, yes) + Math.max(0, no);
  if (total <= 0) return null;
  return Math.round((Math.max(0, yes) / total) * 100);
/** Aggregate views + helpfulness across articles for the admin KB stats strip. */
export function feedbackSummary(articles: Pick<KbArticle, "views" | "helpful_yes" | "helpful_no">[]) {
  return articles.reduce(
    (acc, a) => ({
      views: acc.views + (a.views || 0),
      yes: acc.yes + (a.helpful_yes || 0),
      no: acc.no + (a.helpful_no || 0),
    }),
    { views: 0, yes: 0, no: 0 },
  );
/** Apply document title + `<meta name="description">` for a published KB article. */
export function applyKbSeo(opts: { title: string; description: string; siteName?: string }) {
  const site = opts.siteName?.trim() || "PeltyCMS";
  document.title = `${opts.title} · ${site}`;
  const desc = opts.description.trim();
  let el = document.querySelector<HTMLMetaElement>('meta[name="description"]');
  if (!desc) {
    el?.remove();
    return;
  }
  if (!el) {
    el = document.createElement("meta");
    el.setAttribute("name", "description");
    document.head.appendChild(el);
  }
  el.setAttribute("content", desc.slice(0, META_DESCRIPTION_MAX));
export interface KbRelatedArticle { id: string; slug: string; title: string; category_id: string }
export const RELATED_ARTICLES_MAX = 20;
/** Dedupes, drops self, preserves order, caps at RELATED_ARTICLES_MAX. */
export function normalizeRelatedIds(ids: string[], selfId?: string | null): string[] {
  const seen = new Set<string>();
  const out: string[] = [];
  for (const id of ids) {
    const v = id.trim();
    if (!v || v === selfId || seen.has(v)) continue;
    seen.add(v);
    out.push(v);
    if (out.length >= RELATED_ARTICLES_MAX) break;
  return out;
export type ArticleDraft = {
  related_ids?: string[];
};
/** Body for POST/PUT admin KB articles (locale null = all languages). */
export function articlePayload(d: ArticleDraft, selfId?: string | null): {
  locale: string | null;
  is_published: boolean;
  related_ids: string[];
} {
    category_id: String(d.category_id),
    slug: String(d.slug),
    title: String(d.title),
    body: String(d.body),
    related_ids: normalizeRelatedIds(d.related_ids ?? [], selfId),
export function toggleRelatedId(ids: string[], id: string, on: boolean): string[] {
  if (on) return normalizeRelatedIds([...ids, id]);
  return ids.filter((x) => x !== id);
  is_published: boolean; is_featured: boolean; views: number; helpful_yes: number; helpful_no: number; updated_at: string;
export interface KbListItem {
  id: string; category_id: string; slug: string; title: string; excerpt: string; views: number;
  is_featured?: boolean; updated_at: string;
  locale: string | boolean | null;
  is_featured: boolean;
/** Normalize admin article form values before POST/PUT. */
export function articlePayload(d: ArticleDraft) {
    is_featured: Boolean(d.is_featured),
/** Featured strip on KB home (no search / no category filter). */
export function showFeaturedHome(q: string, category: string | null, featured: KbListItem[] | undefined) {
  return !q.trim() && !category && (featured?.length ?? 0) > 0;
/** Drop featured rows from the main grid while the home strip is visible. */
export function articlesForGrid(articles: KbListItem[] | undefined, featured: KbListItem[] | undefined, homeStrip: boolean) {
  const rows = articles ?? [];
  if (!homeStrip) return rows;
  const pinned = new Set((featured ?? []).map((a) => a.id));
  return rows.filter((a) => !pinned.has(a.id));
/** Empty-search suggestions: featured articles when the query matched nothing. */
export function emptySearchSuggestions(q: string, articles: KbListItem[] | undefined, featured: KbListItem[] | undefined) {
  if (!q.trim() || (articles?.length ?? 0) > 0) return [];
  return featured ?? [];
export type HighlightPart = { text: string; match: boolean };
/** Split alphanumeric query tokens (same spirit as the API tsquery). */
export function searchTokens(q: string): string[] {
  for (const raw of q.split(/[^0-9A-Za-z]+/)) {
    const t = raw.toLowerCase();
    if (t.length < 2 || seen.has(t)) continue;
    seen.add(t);
    out.push(t);
    if (out.length >= 8) break;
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
  return parts;
/** Popular strip on KB home (no search query). Category filter is fine. */
export function showPopularHome(q: string, popular: KbListItem[] | undefined) {
  return !q.trim() && (popular?.length ?? 0) > 0;
/** Drop popular rows from the main grid while the home strip is visible. */
export function articlesForGrid(articles: KbListItem[] | undefined, popular: KbListItem[] | undefined, homeStrip: boolean) {
  const pinned = new Set((popular ?? []).map((a) => a.id));
/** Empty-search / empty-category suggestions from popular articles. */
export function emptySearchSuggestions(q: string, category: string | null, articles: KbListItem[] | undefined, popular: KbListItem[] | undefined) {
  if ((articles?.length ?? 0) > 0) return [];
  if (!q.trim() && !category) return [];
  return popular ?? [];
/** Read initial category UUID from `?category=` (ignore junk). */
export function categoryFromSearch(search: string): string | null {
  const raw = new URLSearchParams(search).get("category")?.trim() ?? "";
  return /^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/i.test(raw) ? raw.toLowerCase() : null;
/** Keep `q` / `category` in the address bar so share/back works. */
export function kbSearchPath(q: string, category: string | null): string {
  const p = new URLSearchParams();
  const query = q.trim().slice(0, 200);
  if (query) p.set("q", query);
  if (category) p.set("category", category);
  const s = p.toString();
  return s ? `/kb?${s}` : "/kb";
