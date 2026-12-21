// @vitest-environment jsdom
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { cleanup, createEvent, fireEvent, render, screen } from "@testing-library/react";
import { Button } from "./button";
import { Dialog, DialogContent, DialogFooter, DialogTitle } from "./dialog";
import { handleSaveShortcut } from "@/lib/saveShortcut";

// The app installs this listener once (useSaveShortcut in App).
beforeEach(() => document.addEventListener("keydown", handleSaveShortcut));
afterEach(() => { cleanup(); document.removeEventListener("keydown", handleSaveShortcut); });
const press = (el: HTMLElement, init: object = { key: "s", ctrlKey: true }) => {
  const e = createEvent.keyDown(el, init);
  fireEvent(el, e);
  return e;
};

describe("dialog save shortcut", () => {
  it("presses the primary footer button on Ctrl+S and Cmd+S, not on a plain s", () => {
    const save = vi.fn<() => void>(), cancel = vi.fn<() => void>();
    render(<Dialog open><DialogContent aria-describedby={undefined}><DialogTitle>x</DialogTitle><input aria-label="name" /><DialogFooter><Button type="submit" onClick={save}>Save</Button><Button variant="outline" onClick={cancel}>Cancel</Button></DialogFooter></DialogContent></Dialog>);
    const input = screen.getByLabelText("name");
    expect(press(input).defaultPrevented).toBe(true);
    press(input, { key: "s", metaKey: true });
    expect(press(input, { key: "s" }).defaultPrevented).toBe(false);
    press(input, { key: "s", ctrlKey: true, repeat: true });
    expect(save).toHaveBeenCalledTimes(2);
    expect(cancel).not.toHaveBeenCalled();
  });
  it("skips disabled, destructive and opted-out dialogs but still blocks the browser's save", () => {
    const run = vi.fn<() => void>();
    const dialog = (props: object, button: object) => <Dialog open><DialogContent aria-describedby={undefined} {...props}><DialogTitle>x</DialogTitle><DialogFooter><Button type="submit" onClick={run} {...button}>Go</Button></DialogFooter></DialogContent></Dialog>;
    for (const [props, button] of [[{}, { disabled: true }], [{}, { variant: "destructive" }], [{ saveShortcut: false }, {}]] as const) {
      render(dialog(props, button));
      expect(press(screen.getByRole("dialog")).defaultPrevented).toBe(true);
      cleanup();
    }
    expect(run).not.toHaveBeenCalled();
  });
  it("saves only the inner of two nested dialogs, and never submits the outer form", () => {
    const outer = vi.fn<(e: React.FormEvent) => void>((e) => e.preventDefault()), inner = vi.fn<(e: React.FormEvent) => void>((e) => e.preventDefault());
    render(
      <Dialog open><DialogContent aria-describedby={undefined}><DialogTitle>outer</DialogTitle>
        <form onSubmit={outer}>
          <Dialog open><DialogContent aria-describedby={undefined}><DialogTitle>inner</DialogTitle><form onSubmit={inner}><input aria-label="inner name" /><DialogFooter><Button type="submit">Create</Button></DialogFooter></form></DialogContent></Dialog>
          <DialogFooter><Button type="submit">Save</Button></DialogFooter>
        </form></DialogContent></Dialog>,
    );
    screen.getByLabelText("inner name").focus();
    press(screen.getByLabelText("inner name"));
    expect(inner).toHaveBeenCalledTimes(1);
    expect(outer).not.toHaveBeenCalled();
  });
});
