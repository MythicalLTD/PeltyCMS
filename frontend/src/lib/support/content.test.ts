// @vitest-environment node
import { describe, expect, it } from "vitest";
import { RELATED_ARTICLES_MAX, articlePayload, normalizeRelatedIds, toggleRelatedId } from "./content";

describe("normalizeRelatedIds", () => {
  it("dedupes, drops self, preserves order, and caps length", () => {
    expect(normalizeRelatedIds(["a", " b ", "a", "self", "c"], "self")).toEqual(["a", "b", "c"]);
    const many = Array.from({ length: RELATED_ARTICLES_MAX + 5 }, (_, i) => `id-${i}`);
    expect(normalizeRelatedIds(many)).toHaveLength(RELATED_ARTICLES_MAX);
  });
});

describe("toggleRelatedId", () => {
  it("adds and removes without duplicates", () => {
    expect(toggleRelatedId(["a"], "b", true)).toEqual(["a", "b"]);
    expect(toggleRelatedId(["a", "b"], "a", false)).toEqual(["b"]);
    expect(toggleRelatedId(["a"], "a", true)).toEqual(["a"]);
  });
});

describe("articlePayload", () => {
  it("normalizes locale / published and related_ids", () => {
    expect(articlePayload({
      category_id: "c1",
      slug: "reset",
      title: "Reset",
      body: "Steps",
      locale: "",
      is_published: true,
      related_ids: ["r1", "c1-self", "r1"],
    }, "c1-self")).toEqual({
      category_id: "c1",
      slug: "reset",
      title: "Reset",
      body: "Steps",
      locale: null,
      is_published: true,
      related_ids: ["r1"],
    });
  });
});
