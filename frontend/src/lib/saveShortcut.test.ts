// @vitest-environment jsdom
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { handleSaveShortcut } from "./saveShortcut";

const dialog = (inner: string, slot = "dialog-content") => `<div data-slot="${slot}" data-state="open">${inner}</div>`;
const footer = (inner: string, attrs = "") => `<div data-slot="dialog-footer" ${attrs}>${inner}</div>`;
let clicked: string[] = [];

function press(html: string, init: KeyboardEventInit = {}, focus?: string) {
  document.body.innerHTML = html;
  clicked = [];
  document.querySelectorAll("button").forEach((b) => b.addEventListener("click", (e) => { e.preventDefault(); clicked.push(b.id); }));
  if (focus) document.getElementById(focus)!.focus();
  const e = new KeyboardEvent("keydown", { key: "s", ctrlKey: true, cancelable: true, ...init });
  handleSaveShortcut(e);
  return e.defaultPrevented;
}
beforeEach(() => { window.history.replaceState(null, "", "/"); });
afterEach(() => { document.body.innerHTML = ""; vi.restoreAllMocks(); });

describe("handleSaveShortcut", () => {
  it("presses the submit or the only footer button of the top dialog", () => {
    expect(press(dialog(footer('<button id="a" type="submit">')))).toBe(true);
    expect(clicked).toEqual(["a"]);
    press(dialog(footer('<button id="a">')) + dialog(footer('<button id="d" data-draft-discard></button><button id="b">')), { ctrlKey: false, metaKey: true });
    expect(clicked).toEqual(["b"]);
  });
  it("does nothing for destructive, opted-out, disabled, ambiguous, held-down or confirm cases, but still blocks the browser's save", () => {
    for (const html of [
      dialog(footer('<button id="a" type="submit" data-variant="destructive">')),
      dialog(footer('<button id="a">', 'data-save-shortcut="off"')),
      dialog(footer('<button id="a" type="submit" disabled>')),
      dialog(footer('<button id="a"></button><button id="b"></button>')),
      dialog(footer('<button id="a" type="submit">')) + dialog('<button id="b"></button>', "alert-dialog-content"),
    ]) { expect(press(html)).toBe(true); expect(clicked).toEqual([]); }
    press(dialog(footer('<button id="a" type="submit">')), { repeat: true });
    expect(clicked).toEqual([]);
  });
  it("saves the focused form on admin pages only", () => {
    const page = '<form><input id="i"><button id="a" type="submit"></button></form>';
    expect(press(page, {}, "i")).toBe(false);
    window.history.replaceState(null, "", "/admin/settings");
    expect(press(page, {}, "i")).toBe(true);
    expect(clicked).toEqual(["a"]);
  });
});
