import { describe, expect, it } from "vitest";
import { categoryPayload } from "./content";

describe("categoryPayload", () => {
  it("coerces sort_order from the editor draft to a number", () => {
    expect(categoryPayload({ slug: "getting-started", name: "Getting started", description: "First steps", sort_order: "5" }))
      .toEqual({ slug: "getting-started", name: "Getting started", description: "First steps", sort_order: 5 });
    expect(categoryPayload({ slug: "x", name: "X", description: "", sort_order: "" })).toMatchObject({ sort_order: 0 });
  });
});
// @vitest-environment jsdom
import { afterEach, describe, expect, it } from "vitest";
import { articlePayload, applyKbSeo, feedbackSummary, helpfulRate, META_DESCRIPTION_MAX } from "./content";
describe("articlePayload", () => {
  it("trims meta_description and normalizes locale / published", () => {
    expect(articlePayload({
      category_id: "c1",
      slug: "reset-password",
      title: "Reset password",
      body: "Steps",
      meta_description: "  How to reset your password  ",
      locale: "",
      is_published: true,
    })).toEqual({
      category_id: "c1",
      slug: "reset-password",
      title: "Reset password",
      body: "Steps",
      meta_description: "How to reset your password",
      locale: null,
      is_published: true,
    });
  it("caps meta_description length", () => {
    const long = "x".repeat(META_DESCRIPTION_MAX + 40);
    expect(articlePayload({
      category_id: "c", slug: "s", title: "t", body: "b", meta_description: long, locale: "en", is_published: false,
    }).meta_description).toHaveLength(META_DESCRIPTION_MAX);
describe("helpfulRate / feedbackSummary", () => {
  it("returns null with no votes and a rounded percent otherwise", () => {
    expect(helpfulRate(0, 0)).toBeNull();
    expect(helpfulRate(3, 1)).toBe(75);
    expect(helpfulRate(1, 1)).toBe(50);
  it("sums views and votes for the admin stats strip", () => {
    expect(feedbackSummary([
      { views: 10, helpful_yes: 4, helpful_no: 1 },
      { views: 5, helpful_yes: 0, helpful_no: 2 },
    ])).toEqual({ views: 15, yes: 4, no: 3 });
    expect(feedbackSummary([])).toEqual({ views: 0, yes: 0, no: 0 });
describe("applyKbSeo", () => {
  afterEach(() => {
    document.title = "";
    document.querySelectorAll('meta[name="description"]').forEach((n) => n.remove());
  it("sets title and meta description, then clears the meta when empty", () => {
    applyKbSeo({ title: "Reset password", description: "How to reset", siteName: "Acme" });
    expect(document.title).toBe("Reset password · Acme");
    expect(document.querySelector('meta[name="description"]')?.getAttribute("content")).toBe("How to reset");
    applyKbSeo({ title: "Reset password", description: "   ", siteName: "Acme" });
    expect(document.querySelector('meta[name="description"]')).toBeNull();
// @vitest-environment node
import { RELATED_ARTICLES_MAX, articlePayload, normalizeRelatedIds, toggleRelatedId } from "./content";
describe("normalizeRelatedIds", () => {
  it("dedupes, drops self, preserves order, and caps length", () => {
    expect(normalizeRelatedIds(["a", " b ", "a", "self", "c"], "self")).toEqual(["a", "b", "c"]);
    const many = Array.from({ length: RELATED_ARTICLES_MAX + 5 }, (_, i) => `id-${i}`);
    expect(normalizeRelatedIds(many)).toHaveLength(RELATED_ARTICLES_MAX);
describe("toggleRelatedId", () => {
  it("adds and removes without duplicates", () => {
    expect(toggleRelatedId(["a"], "b", true)).toEqual(["a", "b"]);
    expect(toggleRelatedId(["a", "b"], "a", false)).toEqual(["b"]);
    expect(toggleRelatedId(["a"], "a", true)).toEqual(["a"]);
  it("normalizes locale / published and related_ids", () => {
      slug: "reset",
      title: "Reset",
      related_ids: ["r1", "c1-self", "r1"],
    }, "c1-self")).toEqual({
      slug: "reset",
      title: "Reset",
      related_ids: ["r1"],
import { articlePayload, articlesForGrid, emptySearchSuggestions, showFeaturedHome, type KbListItem } from "./content";
const item = (slug: string, featured = true): KbListItem => ({
  id: slug,
  category_id: "c",
  slug,
  title: slug,
  excerpt: "",
  views: 1,
  is_featured: featured,
  updated_at: "2026-01-01T00:00:00Z",
  it("normalizes locale and featured flags", () => {
      is_featured: true,
      is_featured: true,
describe("showFeaturedHome", () => {
  it("only shows the strip on the unfiltered KB home", () => {
    const featured = [item("a")];
    expect(showFeaturedHome("", null, featured)).toBe(true);
    expect(showFeaturedHome("vps", null, featured)).toBe(false);
    expect(showFeaturedHome("", "cat-1", featured)).toBe(false);
    expect(showFeaturedHome("", null, [])).toBe(false);
    expect(showFeaturedHome("", null, undefined)).toBe(false);
describe("articlesForGrid", () => {
  it("dedupes featured rows only while the home strip is shown", () => {
    const featured = [item("pinned")];
    const articles = [item("pinned"), item("other", false)];
    expect(articlesForGrid(articles, featured, true).map((a) => a.slug)).toEqual(["other"]);
    expect(articlesForGrid(articles, featured, false).map((a) => a.slug)).toEqual(["pinned", "other"]);
describe("emptySearchSuggestions", () => {
  it("returns featured articles only when a search has no hits", () => {
    const featured = [item("pinned"), item("also")];
    expect(emptySearchSuggestions("xyzzy", [], featured)).toEqual(featured);
    expect(emptySearchSuggestions("xyzzy", [item("hit", false)], featured)).toEqual([]);
    expect(emptySearchSuggestions("", [], featured)).toEqual([]);
    expect(emptySearchSuggestions("xyzzy", undefined, undefined)).toEqual([]);
import {
  articlesForGrid,
  categoryFromSearch,
  emptySearchSuggestions,
  highlightMatches,
  kbSearchPath,
  searchTokens,
  showPopularHome,
  type KbListItem,
} from "./content";
const item = (slug: string, views = 1): KbListItem => ({
  views,
describe("searchTokens", () => {
  it("lowercases, dedupes, and drops short tokens", () => {
    expect(searchTokens("My VPS is DOWN, vps!")).toEqual(["my", "vps", "is", "down"]);
    expect(searchTokens("a !!")).toEqual([]);
describe("highlightMatches", () => {
  it("marks case-insensitive query hits without inventing HTML", () => {
    expect(highlightMatches("Reset Password Guide", "password")).toEqual([
      { text: "Reset ", match: false },
      { text: "Password", match: true },
      { text: " Guide", match: false },
    ]);
    expect(highlightMatches("plain", "")).toEqual([{ text: "plain", match: false }]);
    expect(highlightMatches("plain", "zzz")).toEqual([{ text: "plain", match: false }]);
describe("showPopularHome", () => {
  it("only shows the strip when there is no search query", () => {
    const popular = [item("a")];
    expect(showPopularHome("", popular)).toBe(true);
    expect(showPopularHome("vps", popular)).toBe(false);
    expect(showPopularHome("", [])).toBe(false);
    expect(showPopularHome("", undefined)).toBe(false);
  it("dedupes popular rows only while the home strip is shown", () => {
    const popular = [item("hot")];
    const articles = [item("hot"), item("other")];
    expect(articlesForGrid(articles, popular, true).map((a) => a.slug)).toEqual(["other"]);
    expect(articlesForGrid(articles, popular, false).map((a) => a.slug)).toEqual(["hot", "other"]);
  it("returns popular articles when a search or category filter has no hits", () => {
    const popular = [item("hot"), item("also")];
    expect(emptySearchSuggestions("xyzzy", null, [], popular)).toEqual(popular);
    expect(emptySearchSuggestions("", "cat-1", [], popular)).toEqual(popular);
    expect(emptySearchSuggestions("xyzzy", null, [item("hit")], popular)).toEqual([]);
    expect(emptySearchSuggestions("", null, [], popular)).toEqual([]);
    expect(emptySearchSuggestions("xyzzy", null, undefined, undefined)).toEqual([]);
describe("categoryFromSearch / kbSearchPath", () => {
  it("parses UUID categories and builds shareable paths", () => {
    const id = "11111111-1111-4111-8111-111111111111";
    expect(categoryFromSearch(`?q=dns&category=${id}`)).toBe(id);
    expect(categoryFromSearch("?category=not-a-uuid")).toBeNull();
    expect(kbSearchPath(" dns ", id)).toBe(`/kb?q=dns&category=${id}`);
    expect(kbSearchPath("", null)).toBe("/kb");
  applyKbSeo,
  articlePayload,
  cleanupKbSeo,
  feedbackSummary,
  hasKbVote,
  helpfulRate,
  kbMetaDescription,
  kbVoteStorageKey,
  markKbVote,
  META_DESCRIPTION_MAX,
describe("kbMetaDescription", () => {
  it("falls back to a trimmed body excerpt when meta is blank", () => {
    const body = "Hello   world ".repeat(40);
    expect(kbMetaDescription({ meta_description: "", body })).toMatch(/…$/);
    expect(kbMetaDescription({ meta_description: "Custom", body })).toBe("Custom");
    cleanupKbSeo();
  it("sets title, meta description, og tags, and json-ld", () => {
    applyKbSeo({
      description: "How to reset",
      siteName: "Acme",
      url: "https://example.test/kb/reset",
      dateModified: "2024-01-01T00:00:00Z",
    expect(document.querySelector('meta[property="og:description"]')?.getAttribute("content")).toBe("How to reset");
    expect(document.getElementById("kb-article-jsonld")?.textContent).toContain("Reset password");
describe("kb vote session", () => {
    sessionStorage.removeItem(kbVoteStorageKey("demo"));
  it("remembers a vote for the session", () => {
    expect(hasKbVote("demo")).toBe(false);
    markKbVote("demo");
    expect(hasKbVote("demo")).toBe(true);
