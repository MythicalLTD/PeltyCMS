export interface KbCategory { id: string; slug: string; name: string; description: string; sort_order: number; article_count: number }
export interface KbArticle {
  id: string; category_id: string; slug: string; title: string; body: string; locale: string | null;
  is_published: boolean; is_featured: boolean; views: number; helpful_yes: number; helpful_no: number; updated_at: string;
}
export interface KbListItem {
  id: string; category_id: string; slug: string; title: string; excerpt: string; views: number;
  is_featured?: boolean; updated_at: string;
}
export interface Announcement { id: string; title: string; body: string; locale: string | null; is_published: boolean; published_at: string }

export type ArticleDraft = {
  category_id: string;
  slug: string;
  title: string;
  body: string;
  locale: string | boolean | null;
  is_published: boolean;
  is_featured: boolean;
};

/** Normalize admin article form values before POST/PUT. */
export function articlePayload(d: ArticleDraft) {
  return {
    category_id: d.category_id,
    slug: d.slug,
    title: d.title,
    body: d.body,
    locale: d.locale ? String(d.locale) : null,
    is_published: Boolean(d.is_published),
    is_featured: Boolean(d.is_featured),
  };
}

/** Featured strip on KB home (no search / no category filter). */
export function showFeaturedHome(q: string, category: string | null, featured: KbListItem[] | undefined) {
  return !q.trim() && !category && (featured?.length ?? 0) > 0;
}

/** Drop featured rows from the main grid while the home strip is visible. */
export function articlesForGrid(articles: KbListItem[] | undefined, featured: KbListItem[] | undefined, homeStrip: boolean) {
  const rows = articles ?? [];
  if (!homeStrip) return rows;
  const pinned = new Set((featured ?? []).map((a) => a.id));
  return rows.filter((a) => !pinned.has(a.id));
}

/** Empty-search suggestions: featured articles when the query matched nothing. */
export function emptySearchSuggestions(q: string, articles: KbListItem[] | undefined, featured: KbListItem[] | undefined) {
  if (!q.trim() || (articles?.length ?? 0) > 0) return [];
  return featured ?? [];
}
