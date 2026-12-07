/** Markdown helpers for the KB / announcement body editor. Selection-aware
 * wrap/prefix so toolbar buttons behave like a light Markdown editor. */

export type CaretRange = { start: number; end: number };

export function clampRange(value: string, start: number | null, end: number | null): CaretRange {
  const len = value.length;
  const s = Math.max(0, Math.min(start ?? len, len));
  const e = Math.max(s, Math.min(end ?? s, len));
  return { start: s, end: e };
}

/** Wrap the selection (or insert a placeholder) with `before` / `after`. */
export function wrapSelection(
  value: string,
  start: number | null,
  end: number | null,
  before: string,
  after: string,
  placeholder = "text",
): { value: string; start: number; end: number } {
  const r = clampRange(value, start, end);
  const selected = value.slice(r.start, r.end);
  const inner = selected || placeholder;
  const next = value.slice(0, r.start) + before + inner + after + value.slice(r.end);
  const caretStart = r.start + before.length;
  return { value: next, start: caretStart, end: caretStart + inner.length };
}

/** Prefix each selected line (or the current line) with `prefix`. */
export function prefixLines(
  value: string,
  start: number | null,
  end: number | null,
  prefix: string,
): { value: string; start: number; end: number } {
  const r = clampRange(value, start, end);
  const lineStart = value.lastIndexOf("\n", Math.max(0, r.start - 1)) + 1;
  const lineEndIdx = value.indexOf("\n", r.end);
  const lineEnd = lineEndIdx === -1 ? value.length : lineEndIdx;
  const block = value.slice(lineStart, lineEnd);
  const lines = block.length ? block.split("\n") : [""];
  const rewritten = lines.map((l) => (l.startsWith(prefix) ? l : `${prefix}${l || "item"}`)).join("\n");
  const next = value.slice(0, lineStart) + rewritten + value.slice(lineEnd);
  return { value: next, start: lineStart, end: lineStart + rewritten.length };
}

export type MdAction = "bold" | "italic" | "heading" | "list" | "link" | "code";

export function applyMdAction(
  value: string,
  start: number | null,
  end: number | null,
  action: MdAction,
): { value: string; start: number; end: number } {
  switch (action) {
    case "bold":
      return wrapSelection(value, start, end, "**", "**", "bold");
    case "italic":
      return wrapSelection(value, start, end, "*", "*", "italic");
    case "code":
      return wrapSelection(value, start, end, "`", "`", "code");
    case "link":
      return wrapSelection(value, start, end, "[", "](https://)", "link text");
    case "heading":
      return prefixLines(value, start, end, "## ");
    case "list":
      return prefixLines(value, start, end, "- ");
  }
}
