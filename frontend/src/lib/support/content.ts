export interface KbCategory { id: string; slug: string; name: string; description: string; sort_order: number; article_count: number }
export interface KbArticle {
  id: string; category_id: string; slug: string; title: string; body: string; locale: string | null;
  is_published: boolean; views: number; helpful_yes: number; helpful_no: number; updated_at: string;
}
export interface KbListItem { id: string; category_id: string; slug: string; title: string; excerpt: string; views: number; updated_at: string }
export interface KbRelatedArticle { id: string; slug: string; title: string; category_id: string }
export interface Announcement { id: string; title: string; body: string; locale: string | null; is_published: boolean; published_at: string }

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
  }
  return out;
}

export type ArticleDraft = {
  category_id: string;
  slug: string;
  title: string;
  body: string;
  locale: string | boolean;
  is_published: string | boolean;
  related_ids?: string[];
};

/** Body for POST/PUT admin KB articles (locale null = all languages). */
export function articlePayload(d: ArticleDraft, selfId?: string | null): {
  category_id: string;
  slug: string;
  title: string;
  body: string;
  locale: string | null;
  is_published: boolean;
  related_ids: string[];
} {
  return {
    category_id: String(d.category_id),
    slug: String(d.slug),
    title: String(d.title),
    body: String(d.body),
    locale: d.locale ? String(d.locale) : null,
    is_published: Boolean(d.is_published),
    related_ids: normalizeRelatedIds(d.related_ids ?? [], selfId),
  };
}

export function toggleRelatedId(ids: string[], id: string, on: boolean): string[] {
  if (on) return normalizeRelatedIds([...ids, id]);
  return ids.filter((x) => x !== id);
}
