export interface KbCategory { id: string; slug: string; name: string; description: string; sort_order: number; article_count: number }
export interface KbArticle {
  id: string; category_id: string; slug: string; title: string; body: string; meta_description: string; locale: string | null;
  is_published: boolean; views: number; helpful_yes: number; helpful_no: number; updated_at: string;
}
export interface KbListItem { id: string; category_id: string; slug: string; title: string; excerpt: string; views: number; updated_at: string }
export interface Announcement { id: string; title: string; body: string; locale: string | null; is_published: boolean; published_at: string }

export const META_DESCRIPTION_MAX = 300;
export const KB_LIST_EXCERPT_MAX = 180;

const KB_SEO_ATTR = "data-kb-seo";
const KB_JSONLD_ID = "kb-article-jsonld";
const KB_VOTE_PREFIX = "pelty.kb.vote:";

/** Collapse whitespace and cap length (matches public list excerpts). */
export function kbBodyExcerpt(body: string, max = KB_LIST_EXCERPT_MAX): string {
  const one = body.split(/\s+/).filter(Boolean).join(" ");
  if (one.length <= max) return one;
  return `${one.slice(0, max)}…`;
}

/** Meta description for document head: explicit meta, else body excerpt. */
export function kbMetaDescription(article: { meta_description: string; body: string }): string {
  const explicit = article.meta_description.trim();
  if (explicit) return explicit.slice(0, META_DESCRIPTION_MAX);
  return kbBodyExcerpt(article.body, META_DESCRIPTION_MAX);
}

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
}

/** Percent of “yes” votes, or `null` when nobody has voted yet. */
export function helpfulRate(yes: number, no: number): number | null {
  const total = Math.max(0, yes) + Math.max(0, no);
  if (total <= 0) return null;
  return Math.round((Math.max(0, yes) / total) * 100);
}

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
}

function upsertSeoMeta(attr: "name" | "property", key: string, content: string) {
  const sel = `meta[${attr}="${key}"][${KB_SEO_ATTR}]`;
  let el = document.querySelector<HTMLMetaElement>(sel);
  if (!el) {
    el = document.createElement("meta");
    el.setAttribute(attr, key);
    el.setAttribute(KB_SEO_ATTR, "1");
    document.head.appendChild(el);
  }
  el.setAttribute("content", content);
}

/** Remove tags managed by {@link applyKbSeo} (e.g. on route leave). */
export function cleanupKbSeo(previousTitle?: string) {
  document.querySelectorAll(`meta[${KB_SEO_ATTR}]`).forEach((n) => n.remove());
  document.getElementById(KB_JSONLD_ID)?.remove();
  if (previousTitle) document.title = previousTitle;
}

/** Apply document title, meta / Open Graph tags, and JSON-LD for a published KB article. */
export function applyKbSeo(opts: {
  title: string;
  description: string;
  siteName?: string;
  url?: string;
  dateModified?: string;
}) {
  const site = opts.siteName?.trim() || "PeltyCMS";
  const desc = opts.description.trim().slice(0, META_DESCRIPTION_MAX);
  document.title = `${opts.title} · ${site}`;
  if (!desc) {
    document.querySelectorAll(`meta[${KB_SEO_ATTR}]`).forEach((n) => n.remove());
    document.getElementById(KB_JSONLD_ID)?.remove();
    return;
  }
  upsertSeoMeta("name", "description", desc);
  upsertSeoMeta("property", "og:title", `${opts.title} · ${site}`);
  upsertSeoMeta("property", "og:description", desc);
  upsertSeoMeta("property", "og:type", "article");
  if (opts.url) upsertSeoMeta("property", "og:url", opts.url);
  let ld = document.getElementById(KB_JSONLD_ID) as HTMLScriptElement | null;
  if (!ld) {
    ld = document.createElement("script");
    ld.id = KB_JSONLD_ID;
    ld.type = "application/ld+json";
    ld.setAttribute(KB_SEO_ATTR, "1");
    document.head.appendChild(ld);
  }
  ld.textContent = JSON.stringify({
    "@context": "https://schema.org",
    "@type": "Article",
    headline: opts.title,
    description: desc,
    ...(opts.url ? { url: opts.url } : {}),
    ...(opts.dateModified ? { dateModified: opts.dateModified } : {}),
  });
}

export function kbVoteStorageKey(slug: string): string {
  return `${KB_VOTE_PREFIX}${slug}`;
}

export function hasKbVote(slug: string): boolean {
  try {
    return sessionStorage.getItem(kbVoteStorageKey(slug)) === "1";
  } catch {
    return false;
  }
}

export function markKbVote(slug: string): void {
  try {
    sessionStorage.setItem(kbVoteStorageKey(slug), "1");
  } catch {
    /* private mode / quota */
  }
}