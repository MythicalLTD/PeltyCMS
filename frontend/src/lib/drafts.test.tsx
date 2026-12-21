// @vitest-environment jsdom
import { useState } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { clearDrafts } from "./draft-storage";
import { useDialogDraft } from "./drafts";

const KEY = "pelty-draft:u1:note";
beforeEach(() => { localStorage.clear(); localStorage.setItem("pelty-cache-user", "u1"); });
afterEach(cleanup);

function Note({ initial = "" }: { initial?: string }) {
  const [open, setOpen] = useState(false);
  const [text, setText] = useState("");
  const draft = useDialogDraft("note", open, { text }, (v) => setText(v.text));
  return (
    <>
      <button onClick={() => { setOpen(true); setText(initial); }}>open</button>
      <button onClick={() => setOpen(false)}>close</button>
      <button onClick={() => { draft.clear(); setOpen(false); }}>sent</button>
      <button onClick={draft.discard}>discard</button>
      <input aria-label="text" value={text} onChange={(e) => setText(e.target.value)} />
      <p>{draft.status}</p>
    </>
  );
}
const click = (name: string) => fireEvent.click(screen.getByText(name));
const input = () => screen.getByLabelText("text") as HTMLInputElement;
const type = (value: string) => fireEvent.change(input(), { target: { value } });

describe("useDialogDraft", () => {
  it("restores unsent input, also after a reload, and can discard it", () => {
    const { unmount } = render(<Note />);
    click("open"); type("hello"); click("close");
    unmount();
    render(<Note />);
    click("open");
    expect(input().value).toBe("hello");
    expect(screen.getByText("restored")).toBeTruthy();
    click("discard");
    expect(input().value).toBe("");
    expect(localStorage.getItem(KEY)).toBeNull();
  });

  it("forgets the draft once it is sent", () => {
    render(<Note />);
    click("open"); type("hello"); click("sent"); click("open");
    expect(input().value).toBe("");
    expect(localStorage.getItem(KEY)).toBeNull();
  });

  it("saves while the dialog stays open", () => {
    vi.useFakeTimers();
    try {
      render(<Note />);
      click("open"); type("hello");
      vi.advanceTimersByTime(500);
      expect(localStorage.getItem(KEY)).toContain("hello");
    } finally { vi.useRealTimers(); }
  });

  it("drops a draft when the record changed underneath it", () => {
    const { unmount } = render(<Note initial="v1" />);
    click("open"); type("mine"); click("close");
    unmount();
    render(<Note initial="v2" />);
    click("open");
    expect(input().value).toBe("v2");
  });

  it("stores nothing when signed out, and clears other users' drafts", () => {
    localStorage.setItem("pelty-draft:u2:note", "x");
    localStorage.setItem(KEY, "y");
    clearDrafts("u1");
    expect(localStorage.getItem("pelty-draft:u2:note")).toBeNull();
    expect(localStorage.getItem(KEY)).toBe("y");
    clearDrafts();
    localStorage.removeItem("pelty-cache-user");
    render(<Note />);
    click("open"); type("hello"); click("close");
    expect(localStorage.length).toBe(0);
  });
});
