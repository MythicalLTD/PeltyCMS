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
