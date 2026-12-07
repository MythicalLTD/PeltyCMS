// @vitest-environment node
import { describe, expect, it } from "vitest";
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
});

describe("articlePayload", () => {
  it("normalizes locale and featured flags", () => {
    expect(articlePayload({
      category_id: "c1",
      slug: "reset-password",
      title: "Reset password",
      body: "Steps",
      locale: "",
      is_published: true,
      is_featured: true,
    })).toEqual({
      category_id: "c1",
      slug: "reset-password",
      title: "Reset password",
      body: "Steps",
      locale: null,
      is_published: true,
      is_featured: true,
    });
  });
});

describe("showFeaturedHome", () => {
  it("only shows the strip on the unfiltered KB home", () => {
    const featured = [item("a")];
    expect(showFeaturedHome("", null, featured)).toBe(true);
    expect(showFeaturedHome("vps", null, featured)).toBe(false);
    expect(showFeaturedHome("", "cat-1", featured)).toBe(false);
    expect(showFeaturedHome("", null, [])).toBe(false);
    expect(showFeaturedHome("", null, undefined)).toBe(false);
  });
});

describe("articlesForGrid", () => {
  it("dedupes featured rows only while the home strip is shown", () => {
    const featured = [item("pinned")];
    const articles = [item("pinned"), item("other", false)];
    expect(articlesForGrid(articles, featured, true).map((a) => a.slug)).toEqual(["other"]);
    expect(articlesForGrid(articles, featured, false).map((a) => a.slug)).toEqual(["pinned", "other"]);
  });
});

describe("emptySearchSuggestions", () => {
  it("returns featured articles only when a search has no hits", () => {
    const featured = [item("pinned"), item("also")];
    expect(emptySearchSuggestions("xyzzy", [], featured)).toEqual(featured);
    expect(emptySearchSuggestions("xyzzy", [item("hit", false)], featured)).toEqual([]);
    expect(emptySearchSuggestions("", [], featured)).toEqual([]);
    expect(emptySearchSuggestions("xyzzy", undefined, undefined)).toEqual([]);
  });
});
