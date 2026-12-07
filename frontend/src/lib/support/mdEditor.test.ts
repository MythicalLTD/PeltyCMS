import { describe, expect, it } from "vitest";
import { applyMdAction, clampRange, prefixLines, wrapSelection } from "./mdEditor";

describe("mdEditor", () => {
  it("clamps caret ranges into the value", () => {
    expect(clampRange("abc", -2, 99)).toEqual({ start: 0, end: 3 });
    expect(clampRange("abc", null, null)).toEqual({ start: 3, end: 3 });
  });

  it("wraps a selection and inserts a placeholder when empty", () => {
    expect(wrapSelection("hello world", 0, 5, "**", "**")).toEqual({
      value: "**hello** world",
      start: 2,
      end: 7,
    });
    expect(wrapSelection("", 0, 0, "**", "**", "bold")).toEqual({
      value: "**bold**",
      start: 2,
      end: 6,
    });
  });

  it("prefixes the current or selected lines", () => {
    expect(prefixLines("one\ntwo\nthree", 4, 7, "- ")).toEqual({
      value: "one\n- two\nthree",
      start: 4,
      end: 9,
    });
    expect(prefixLines("plain", 2, 2, "## ")).toEqual({
      value: "## plain",
      start: 0,
      end: 8,
    });
    expect(prefixLines("- already", 0, 9, "- ")).toEqual({
      value: "- already",
      start: 0,
      end: 9,
    });
  });

  it("maps toolbar actions to markdown markers", () => {
    expect(applyMdAction("hi", 0, 2, "bold").value).toBe("**hi**");
    expect(applyMdAction("hi", 0, 2, "italic").value).toBe("*hi*");
    expect(applyMdAction("hi", 0, 2, "code").value).toBe("`hi`");
    expect(applyMdAction("docs", 0, 4, "link").value).toBe("[docs](https://)");
    expect(applyMdAction("Title", 0, 5, "heading").value).toBe("## Title");
    expect(applyMdAction("item", 0, 4, "list").value).toBe("- item");
  });
});
