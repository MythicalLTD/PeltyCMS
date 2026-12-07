// @vitest-environment jsdom
import { afterEach, describe, expect, it } from "vitest";
import {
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
} from "./content";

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
  });

  it("caps meta_description length", () => {
    const long = "x".repeat(META_DESCRIPTION_MAX + 40);
    expect(articlePayload({
      category_id: "c", slug: "s", title: "t", body: "b", meta_description: long, locale: "en", is_published: false,
    }).meta_description).toHaveLength(META_DESCRIPTION_MAX);
  });
});

describe("kbMetaDescription", () => {
  it("falls back to a trimmed body excerpt when meta is blank", () => {
    const body = "Hello   world ".repeat(40);
    expect(kbMetaDescription({ meta_description: "", body })).toMatch(/…$/);
    expect(kbMetaDescription({ meta_description: "Custom", body })).toBe("Custom");
  });
});

describe("helpfulRate / feedbackSummary", () => {
  it("returns null with no votes and a rounded percent otherwise", () => {
    expect(helpfulRate(0, 0)).toBeNull();
    expect(helpfulRate(3, 1)).toBe(75);
    expect(helpfulRate(1, 1)).toBe(50);
  });

  it("sums views and votes for the admin stats strip", () => {
    expect(feedbackSummary([
      { views: 10, helpful_yes: 4, helpful_no: 1 },
      { views: 5, helpful_yes: 0, helpful_no: 2 },
    ])).toEqual({ views: 15, yes: 4, no: 3 });
    expect(feedbackSummary([])).toEqual({ views: 0, yes: 0, no: 0 });
  });
});

describe("applyKbSeo", () => {
  afterEach(() => {
    cleanupKbSeo();
  });

  it("sets title, meta description, og tags, and json-ld", () => {
    applyKbSeo({
      title: "Reset password",
      description: "How to reset",
      siteName: "Acme",
      url: "https://example.test/kb/reset",
      dateModified: "2024-01-01T00:00:00Z",
    });
    expect(document.title).toBe("Reset password · Acme");
    expect(document.querySelector('meta[name="description"]')?.getAttribute("content")).toBe("How to reset");
    expect(document.querySelector('meta[property="og:description"]')?.getAttribute("content")).toBe("How to reset");
    expect(document.getElementById("kb-article-jsonld")?.textContent).toContain("Reset password");
    applyKbSeo({ title: "Reset password", description: "   ", siteName: "Acme" });
    expect(document.querySelector('meta[name="description"]')).toBeNull();
  });
});

describe("kb vote session", () => {
  afterEach(() => {
    sessionStorage.removeItem(kbVoteStorageKey("demo"));
  });

  it("remembers a vote for the session", () => {
    expect(hasKbVote("demo")).toBe(false);
    markKbVote("demo");
    expect(hasKbVote("demo")).toBe(true);
  });
});