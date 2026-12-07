import { describe, expect, it } from "vitest";
import { categoryPayload } from "./content";

describe("categoryPayload", () => {
  it("coerces sort_order from the editor draft to a number", () => {
    expect(categoryPayload({ slug: "getting-started", name: "Getting started", description: "First steps", sort_order: "5" }))
      .toEqual({ slug: "getting-started", name: "Getting started", description: "First steps", sort_order: 5 });
    expect(categoryPayload({ slug: "x", name: "X", description: "", sort_order: "" })).toMatchObject({ sort_order: 0 });
  });
});
