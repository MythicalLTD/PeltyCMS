// @vitest-environment node
import { describe, expect, it } from "vitest";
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
  id: slug,
  category_id: "c",
  slug,
  title: slug,
  excerpt: "",
  views,
  updated_at: "2026-01-01T00:00:00Z",
});

describe("searchTokens", () => {
  it("lowercases, dedupes, and drops short tokens", () => {
    expect(searchTokens("My VPS is DOWN, vps!")).toEqual(["my", "vps", "is", "down"]);
    expect(searchTokens("a !!")).toEqual([]);
  });
});

describe("highlightMatches", () => {
  it("marks case-insensitive query hits without inventing HTML", () => {
    expect(highlightMatches("Reset Password Guide", "password")).toEqual([
      { text: "Reset ", match: false },
      { text: "Password", match: true },
      { text: " Guide", match: false },
    ]);
    expect(highlightMatches("plain", "")).toEqual([{ text: "plain", match: false }]);
    expect(highlightMatches("plain", "zzz")).toEqual([{ text: "plain", match: false }]);
  });
});

describe("showPopularHome", () => {
  it("only shows the strip when there is no search query", () => {
    const popular = [item("a")];
    expect(showPopularHome("", popular)).toBe(true);
    expect(showPopularHome("vps", popular)).toBe(false);
    expect(showPopularHome("", [])).toBe(false);
    expect(showPopularHome("", undefined)).toBe(false);
  });
});

describe("articlesForGrid", () => {
  it("dedupes popular rows only while the home strip is shown", () => {
    const popular = [item("hot")];
    const articles = [item("hot"), item("other")];
    expect(articlesForGrid(articles, popular, true).map((a) => a.slug)).toEqual(["other"]);
    expect(articlesForGrid(articles, popular, false).map((a) => a.slug)).toEqual(["hot", "other"]);
  });
});

describe("emptySearchSuggestions", () => {
  it("returns popular articles when a search or category filter has no hits", () => {
    const popular = [item("hot"), item("also")];
    expect(emptySearchSuggestions("xyzzy", null, [], popular)).toEqual(popular);
    expect(emptySearchSuggestions("", "cat-1", [], popular)).toEqual(popular);
    expect(emptySearchSuggestions("xyzzy", null, [item("hit")], popular)).toEqual([]);
    expect(emptySearchSuggestions("", null, [], popular)).toEqual([]);
    expect(emptySearchSuggestions("xyzzy", null, undefined, undefined)).toEqual([]);
  });
});

describe("categoryFromSearch / kbSearchPath", () => {
  it("parses UUID categories and builds shareable paths", () => {
    const id = "11111111-1111-4111-8111-111111111111";
    expect(categoryFromSearch(`?q=dns&category=${id}`)).toBe(id);
    expect(categoryFromSearch("?category=not-a-uuid")).toBeNull();
    expect(kbSearchPath(" dns ", id)).toBe(`/kb?q=dns&category=${id}`);
    expect(kbSearchPath("", null)).toBe("/kb");
  });
});
