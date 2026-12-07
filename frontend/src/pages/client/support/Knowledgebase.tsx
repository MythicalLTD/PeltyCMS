import { useState } from "react";
import { Link, useParams } from "react-router";
import { useMutation, useQuery } from "@tanstack/react-query";
import { BookOpenTextIcon, MagnifyingGlassIcon, ThumbsDownIcon, ThumbsUpIcon, ArrowLeftIcon, MegaphoneIcon, StarIcon } from "@phosphor-icons/react";
import { PageHeader } from "@/components/PageHeader";
import { EmptyState } from "@/components/EmptyState";
import { MarkdownSafe } from "@/components/MarkdownSafe";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "@/components/ui/card";
import { Input } from "@/components/ui/input";
import { Skeleton } from "@/components/ui/skeleton";
import { api } from "@/lib/api";
import { formatDate } from "@/lib/format";
import { useI18n } from "@/lib/i18n";
import { articlesForGrid, emptySearchSuggestions, showFeaturedHome, type Announcement, type KbArticle, type KbCategory, type KbListItem } from "@/lib/support/content";

function ArticleCard({ a }: { a: KbListItem }) {
  const { t, lang } = useI18n();
  return (
    <Link to={`/kb/${a.slug}`} className="rounded-xl focus-visible:ring-2 focus-visible:ring-ring focus-visible:outline-none">
      <Card className="h-full transition-colors hover:bg-muted/40">
        <CardHeader>
          <CardTitle className="text-base">{a.title}</CardTitle>
          <CardDescription className="line-clamp-2">{a.excerpt}</CardDescription>
        </CardHeader>
        <CardContent className="text-xs text-muted-foreground">{t("content.updated_on", { date: formatDate(a.updated_at, lang) })}</CardContent>
      </Card>
    </Link>
  );
}

export function KnowledgebasePage() {
  const { t, lang } = useI18n();
  // `/kb?q=…` (the support page search) pre-fills the box.
  const [q, setQ] = useState(() => (typeof location === "undefined" ? "" : new URLSearchParams(location.search).get("q") ?? "").slice(0, 200));
  const [cat, setCat] = useState<string | null>(null);
  const params = new URLSearchParams({ locale: lang });
  if (q.trim()) params.set("q", q.trim());
  if (cat) params.set("category", cat);
  const { data, isLoading } = useQuery({
    queryKey: ["kb", lang, q.trim(), cat],
    queryFn: () => api<{ categories: KbCategory[]; articles: KbListItem[]; featured: KbListItem[] }>(`/public/kb?${params}`),
  });
  const featured = data?.featured ?? [];
  const showFeatured = showFeaturedHome(q, cat, featured);
  const gridArticles = articlesForGrid(data?.articles, featured, showFeatured);
  const suggestions = emptySearchSuggestions(q, data?.articles, featured);
  return (
    <div className="flex flex-col gap-6">
      <PageHeader title={t("content.kb")} description={t("content.kb_subtitle")} />
      <div className="relative max-w-xl">
        <MagnifyingGlassIcon aria-hidden className="pointer-events-none absolute top-1/2 left-3 size-4 -translate-y-1/2 text-muted-foreground" />
        <Input className="h-11 pl-9" placeholder={t("content.kb_search")} aria-label={t("content.kb_search")} value={q} onChange={(e) => setQ(e.target.value)} />
      </div>
      {!!data?.categories.length && (
        <div className="flex flex-wrap gap-2">
          <Button size="sm" variant={cat ? "outline" : "secondary"} onClick={() => setCat(null)}>{t("common.all")}</Button>
          {data.categories.map((c) => (
            <Button key={c.id} size="sm" variant={cat === c.id ? "secondary" : "outline"} onClick={() => setCat(c.id)}>
              {c.name}<Badge variant="outline">{c.article_count}</Badge>
            </Button>
          ))}
        </div>
      )}
      {showFeatured && (
        <section className="flex flex-col gap-3" aria-labelledby="kb-featured-heading">
          <div className="flex items-center gap-2">
            <StarIcon aria-hidden className="size-4 text-muted-foreground" weight="fill" />
            <h2 id="kb-featured-heading" className="text-lg font-semibold tracking-tight">{t("content.featured_articles")}</h2>
          </div>
          <div className="grid gap-4 *:min-w-0 md:grid-cols-2">
            {featured.map((a) => <ArticleCard key={a.id} a={a} />)}
          </div>
        </section>
      )}
      {isLoading ? (
        <div className="grid gap-4 *:min-w-0 md:grid-cols-2">{[0, 1, 2, 3].map((i) => <Skeleton key={i} className="h-28" />)}</div>
      ) : !data?.articles.length ? (
        <div className="flex flex-col gap-4">
          <Card><EmptyState icon={BookOpenTextIcon} title={t("content.no_articles")} description={q ? t("content.no_results") : undefined} /></Card>
          {suggestions.length > 0 && (
            <section className="flex flex-col gap-3" aria-labelledby="kb-suggest-heading">
              <h2 id="kb-suggest-heading" className="text-base font-semibold tracking-tight">{t("content.suggested_articles")}</h2>
              <div className="grid gap-4 *:min-w-0 md:grid-cols-2">
                {suggestions.map((a) => <ArticleCard key={a.id} a={a} />)}
              </div>
            </section>
          )}
        </div>
      ) : gridArticles.length === 0 ? null : (
        <div className="grid gap-4 *:min-w-0 md:grid-cols-2">
          {gridArticles.map((a) => <ArticleCard key={a.id} a={a} />)}
        </div>
      )}
    </div>
  );
}

export function KbArticlePage() {
  const { slug = "" } = useParams();
  const { t, lang } = useI18n();
  const { data, isLoading, isError } = useQuery({ queryKey: ["kb", "article", slug], queryFn: () => api<{ article: KbArticle }>(`/public/kb/articles/${encodeURIComponent(slug)}`), retry: false });
  const vote = useMutation({ mutationFn: (helpful: boolean) => api(`/public/kb/articles/${encodeURIComponent(slug)}/vote`, { method: "POST", body: { helpful } }) });
  return (
    <div className="flex flex-col gap-6">
      <div><Button variant="ghost" size="sm" asChild><Link to="/kb"><ArrowLeftIcon aria-hidden />{t("content.kb")}</Link></Button></div>
      {isLoading ? <Skeleton className="h-64" /> : isError || !data ? (
        <Card><EmptyState title={t("common.not_found")} /></Card>
      ) : (
        <Card>
          <CardHeader>
            <div className="flex flex-wrap items-center gap-2">
              <CardTitle className="text-2xl">{data.article.title}</CardTitle>
              {data.article.is_featured && <Badge variant="secondary">{t("content.featured")}</Badge>}
            </div>
            <CardDescription>{t("content.updated_on", { date: formatDate(data.article.updated_at, lang) })}</CardDescription>
          </CardHeader>
          <CardContent className="flex flex-col gap-6">
            <MarkdownSafe source={data.article.body} className="space-y-3 text-sm leading-7 text-foreground break-words [&_h1]:text-xl [&_h2]:text-lg [&_h3]:text-base" />
            <div className="flex flex-wrap items-center gap-2 border-t pt-4">
              {vote.isSuccess ? <span className="text-sm text-muted-foreground">{t("content.thanks_feedback")}</span> : (
                <>
                  <span className="text-sm text-muted-foreground">{t("content.was_helpful")}</span>
                  <Button size="sm" variant="outline" disabled={vote.isPending} onClick={() => vote.mutate(true)}><ThumbsUpIcon aria-hidden />{t("content.yes")}</Button>
                  <Button size="sm" variant="outline" disabled={vote.isPending} onClick={() => vote.mutate(false)}><ThumbsDownIcon aria-hidden />{t("content.no")}</Button>
                </>
              )}
            </div>
          </CardContent>
        </Card>
      )}
    </div>
  );
}

export function AnnouncementsPage() {
  const { t, lang } = useI18n();
  const { data, isLoading } = useQuery({ queryKey: ["announcements", lang], queryFn: () => api<{ items: Announcement[] }>(`/public/announcements?locale=${lang}&per_page=50`) });
  return (
    <div className="flex flex-col gap-6">
      <PageHeader title={t("content.announcements")} />
      {isLoading ? <Skeleton className="h-40" /> : !data?.items.length ? (
        <Card><EmptyState icon={MegaphoneIcon} title={t("content.no_announcements")} /></Card>
      ) : (
        <div className="flex flex-col gap-4">
          {data.items.map((a) => (
            <Card key={a.id}>
              <CardHeader>
                <CardDescription>{formatDate(a.published_at, lang)}</CardDescription>
                <CardTitle className="text-lg">{a.title}</CardTitle>
              </CardHeader>
              <CardContent><MarkdownSafe source={a.body} className="space-y-3 text-sm leading-7 text-foreground break-words" /></CardContent>
            </Card>
          ))}
        </div>
      )}
    </div>
  );
}
import { useEffect, useState } from "react";
import { usePublicSite } from "@/lib/admin/site";
import { applyKbSeo, type Announcement, type KbArticle, type KbCategory, type KbListItem } from "@/lib/support/content";
  const site = usePublicSite();
  useEffect(() => {
    if (!data?.article) return;
    applyKbSeo({
      title: data.article.title,
      description: data.article.meta_description || "",
      siteName: site.data?.config.site_name,
    });
  }, [data?.article, site.data?.config.site_name]);
            <div className="text-sm leading-7 whitespace-pre-wrap break-words">{data.article.body}</div>
            <div className="flex flex-wrap items-center gap-2 border-t pt-4" data-testid="kb-feedback">
                  <Button size="sm" variant="outline" disabled={vote.isPending} onClick={() => vote.mutate(true)} data-testid="kb-vote-yes"><ThumbsUpIcon aria-hidden />{t("content.yes")}</Button>
                  <Button size="sm" variant="outline" disabled={vote.isPending} onClick={() => vote.mutate(false)} data-testid="kb-vote-no"><ThumbsDownIcon aria-hidden />{t("content.no")}</Button>
              <CardContent className="text-sm leading-7 whitespace-pre-wrap break-words">{a.body}</CardContent>
import type { Announcement, KbArticle, KbCategory, KbListItem, KbRelatedArticle } from "@/lib/support/content";
  const { data, isLoading, isError } = useQuery({
    queryKey: ["kb", "article", slug, lang],
    queryFn: () => api<{ article: KbArticle; related: KbRelatedArticle[] }>(`/public/kb/articles/${encodeURIComponent(slug)}?locale=${encodeURIComponent(lang)}`),
    retry: false,
  });
  const related = data?.related ?? [];
        <>
          <Card>
            <CardHeader>
              <CardTitle className="text-2xl">{data.article.title}</CardTitle>
              <CardDescription>{t("content.updated_on", { date: formatDate(data.article.updated_at, lang) })}</CardDescription>
            </CardHeader>
            <CardContent className="flex flex-col gap-6">
              <div className="text-sm leading-7 whitespace-pre-wrap break-words">{data.article.body}</div>
              <div className="flex flex-wrap items-center gap-2 border-t pt-4">
                {vote.isSuccess ? <span className="text-sm text-muted-foreground">{t("content.thanks_feedback")}</span> : (
                  <>
                    <span className="text-sm text-muted-foreground">{t("content.was_helpful")}</span>
                    <Button size="sm" variant="outline" disabled={vote.isPending} onClick={() => vote.mutate(true)}><ThumbsUpIcon aria-hidden />{t("content.yes")}</Button>
                    <Button size="sm" variant="outline" disabled={vote.isPending} onClick={() => vote.mutate(false)}><ThumbsDownIcon aria-hidden />{t("content.no")}</Button>
                  </>
                )}
              </div>
            </CardContent>
          </Card>
          {related.length > 0 && (
            <section className="flex flex-col gap-3" aria-labelledby="kb-related-heading">
              <h2 id="kb-related-heading" className="text-lg font-semibold tracking-tight">{t("content.related_articles")}</h2>
              <ul className="grid gap-3 *:min-w-0 md:grid-cols-2">
                {related.map((a) => (
                  <li key={a.id}>
                    <Link to={`/kb/${a.slug}`} className="block rounded-xl border bg-card px-4 py-3 text-sm font-medium transition-colors hover:bg-muted/40 focus-visible:ring-2 focus-visible:ring-ring focus-visible:outline-none">
                      {a.title}
                    </Link>
                  </li>
                ))}
              </ul>
            </section>
          )}
        </>
import { useEffect, useState, type ReactNode } from "react";
import { BookOpenTextIcon, FireIcon, MagnifyingGlassIcon, ThumbsDownIcon, ThumbsUpIcon, ArrowLeftIcon, MegaphoneIcon } from "@phosphor-icons/react";
import {
  articlesForGrid,
  categoryFromSearch,
  emptySearchSuggestions,
  highlightMatches,
  kbSearchPath,
  showPopularHome,
  type Announcement,
  type KbArticle,
  type KbCategory,
  type KbListItem,
} from "@/lib/support/content";
function Highlighted({ text, q }: { text: string; q: string }) {
  if (!q.trim()) return <>{text}</>;
    <>
      {highlightMatches(text, q).map((p, i) =>
        p.match ? (
          <mark key={i} className="rounded-sm bg-primary/15 text-foreground">
            {p.text}
          </mark>
        ) : (
          <span key={i}>{p.text}</span>
        ),
    </>
function ArticleCard({ a, q }: { a: KbListItem; q?: string }) {
  const query = q?.trim() ?? "";
          <CardTitle className="text-base">
            <Highlighted text={a.title} q={query} />
          </CardTitle>
          <CardDescription className="line-clamp-2">
            <Highlighted text={a.excerpt} q={query} />
          </CardDescription>
        <CardContent className="flex flex-wrap items-center gap-x-3 gap-y-1 text-xs text-muted-foreground">
          <span>{t("content.updated_on", { date: formatDate(a.updated_at, lang) })}</span>
          {a.views > 0 && <span>{t("content.views")}: {a.views}</span>}
        </CardContent>
function ArticleSection({ id, title, icon, articles, q }: { id: string; title: string; icon?: ReactNode; articles: KbListItem[]; q?: string }) {
  if (!articles.length) return null;
    <section className="flex flex-col gap-3" aria-labelledby={id}>
      <div className="flex items-center gap-2">
        {icon}
        <h2 id={id} className="text-lg font-semibold tracking-tight">{title}</h2>
      <div className="grid gap-4 *:min-w-0 md:grid-cols-2">
        {articles.map((a) => (
          <ArticleCard key={a.id} a={a} q={q} />
        ))}
    </section>
  // `/kb?q=…` (the support page search) and `?category=` pre-fill the controls.
  const [cat, setCat] = useState<string | null>(() => (typeof location === "undefined" ? null : categoryFromSearch(location.search)));
    const next = kbSearchPath(q, cat);
    if (typeof location !== "undefined" && `${location.pathname}${location.search}` !== next) {
      window.history.replaceState(null, "", next);
    }
  }, [q, cat]);
    queryFn: () => api<{ categories: KbCategory[]; articles: KbListItem[]; popular: KbListItem[] }>(`/public/kb?${params}`),
  const popular = data?.popular ?? [];
  const showPopular = showPopularHome(q, popular);
  const gridArticles = articlesForGrid(data?.articles, popular, showPopular);
  const suggestions = emptySearchSuggestions(q, cat, data?.articles, popular);
  const searching = !!q.trim();
        <Input className="h-11 pl-9" maxLength={200} placeholder={t("content.kb_search")} aria-label={t("content.kb_search")} value={q} onChange={(e) => setQ(e.target.value)} />
        <fieldset className="flex flex-wrap gap-2 border-0 p-0">
          <legend className="sr-only">{t("content.categories")}</legend>
        </fieldset>
      {showPopular && (
        <ArticleSection
          id="kb-popular-heading"
          title={t("content.popular_articles")}
          icon={<FireIcon aria-hidden className="size-4 text-muted-foreground" weight="fill" />}
          articles={popular}
        />
            <EmptyState
              icon={BookOpenTextIcon}
              title={searching || cat ? t("content.no_results") : t("content.no_articles")}
              description={searching || cat ? t("content.no_results_hint") : undefined}
              action={(searching || cat) ? (
                <div className="flex flex-wrap justify-center gap-2">
                  {searching && <Button size="sm" variant="outline" onClick={() => setQ("")}>{t("content.clear_search")}</Button>}
                  {cat && <Button size="sm" variant="outline" onClick={() => setCat(null)}>{t("content.clear_category")}</Button>}
                </div>
              ) : undefined}
            />
          <ArticleSection
            id="kb-suggest-heading"
            title={t("content.suggested_articles")}
            articles={suggestions}
          />
        <ArticleSection
          id="kb-results-heading"
          title={searching ? t("content.search_results") : t("content.articles")}
          articles={gridArticles}
          q={q}
        />
            <CardTitle className="text-2xl">{data.article.title}</CardTitle>
import { useEffect, useRef, useState } from "react";
import { BookOpenTextIcon, MagnifyingGlassIcon, ThumbsDownIcon, ThumbsUpIcon, ArrowLeftIcon, MegaphoneIcon } from "@phosphor-icons/react";
import { applyKbSeo, cleanupKbSeo, hasKbVote, kbMetaDescription, markKbVote, type Announcement, type KbArticle, type KbCategory, type KbListItem } from "@/lib/support/content";
  const { data, isLoading } = useQuery({ queryKey: ["kb", lang, q.trim(), cat], queryFn: () => api<{ categories: KbCategory[]; articles: KbListItem[] }>(`/public/kb?${params}`) });
        <Card><EmptyState icon={BookOpenTextIcon} title={t("content.no_articles")} description={q ? t("content.no_results") : undefined} /></Card>
          {data.articles.map((a) => (
            <Link key={a.id} to={`/kb/${a.slug}`} className="rounded-xl focus-visible:ring-2 focus-visible:ring-ring focus-visible:outline-none">
              <Card className="h-full transition-colors hover:bg-muted/40">
                <CardHeader>
                  <CardTitle className="text-base">{a.title}</CardTitle>
                  <CardDescription className="line-clamp-2">{a.excerpt}</CardDescription>
                </CardHeader>
                <CardContent className="text-xs text-muted-foreground">{t("content.updated_on", { date: formatDate(a.updated_at, lang) })}</CardContent>
              </Card>
            </Link>
  const prevTitle = useRef(typeof document === "undefined" ? "" : document.title);
    queryKey: ["kb", "article", slug],
    queryFn: () => api<{ article: KbArticle; seo_description: string }>(`/public/kb/articles/${encodeURIComponent(slug)}`),
  const voted = hasKbVote(slug);
  const vote = useMutation({
    mutationFn: (helpful: boolean) => api(`/public/kb/articles/${encodeURIComponent(slug)}/vote`, { method: "POST", body: { helpful } }),
    onSuccess: () => markKbVote(slug),
    const description = data.seo_description || kbMetaDescription(data.article);
    const url = typeof location === "undefined" ? undefined : `${location.origin}${location.pathname}`;
      description,
      url,
      dateModified: data.article.updated_at,
  }, [data?.article, data?.seo_description, site.data?.config.site_name]);
  useEffect(() => () => cleanupKbSeo(prevTitle.current), []);
  const showThanks = voted || vote.isSuccess;
              {showThanks ? <span className="text-sm text-muted-foreground">{t("content.thanks_feedback")}</span> : (
