import { describe, expect, it } from "vitest";
import { blankForm, fieldsForPreview, formPayload, formProducts, missingAnswers, reorderFields, splitList, tldList } from "./orderForms";

describe("order forms", () => {
  it("normalises lists and tlds", () => {
    expect(splitList("a, B  b,a")).toEqual(["a", "b"]);
    expect(tldList(".com, RO ,,.co.uk")).toEqual(["com", "ro", "co.uk"]);
  });
  it("appends checkout and clears redirect", () => {
    const p = formPayload({ ...blankForm, slug: " VPS ", steps: ["product"], redirect_url: " ", fields: [{ key: "k", label: "K", kind: "text", required: false, options: ["x"] }] });
    expect(p.steps).toEqual(["product", "checkout"]);
    expect(p.slug).toBe("vps");
    expect(p.redirect_url).toBeNull();
    expect(p.fields[0]?.options).toEqual([]);
  });
  it("reports missing required answers", () => {
    const f = [
      { key: "a", label: "A", kind: "text" as const, required: true, options: [] },
      { key: "b", label: "B", kind: "checkbox" as const, required: true, options: [] },
      { key: "c", label: "C", kind: "text" as const, required: false, options: [] },
    ];
    expect(missingAnswers(f, { a: "", b: false })).toEqual(["a", "b"]);
    expect(missingAnswers(f, { a: "x", b: true })).toEqual([]);
  });
  it("filters products", () => {
    const items = [{ id: "1" }, { id: "2" }];
    expect(formProducts(null, items)).toHaveLength(2);
    expect(formProducts({ product_ids: ["2"] }, items)).toEqual([{ id: "2" }]);
  });
  it("reorders fields and builds preview labels", () => {
    const f = [
      { key: "a", label: "A", kind: "text" as const, required: false, options: [] },
      { key: "b", label: "", kind: "text" as const, required: false, options: [] },
      { key: "c", label: "", kind: "text" as const, required: false, options: [] },
    ];
    expect(reorderFields(f, 0, 2).map((x) => x.key)).toEqual(["b", "c", "a"]);
    expect(reorderFields(f, 0, 0)).toBe(f);
    expect(fieldsForPreview([{ key: "x", label: "  ", kind: "text", required: false, options: [] }, { key: "", label: "", kind: "text", required: false, options: [] }], "Untitled").map((x) => x.label)).toEqual(["x", "Untitled"]);
  });
});
