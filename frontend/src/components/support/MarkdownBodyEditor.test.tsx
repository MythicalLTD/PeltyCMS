// @vitest-environment jsdom
import { afterEach, expect, it, vi } from "vitest";
import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { MarkdownBodyEditor } from "./MarkdownBodyEditor";

vi.mock("@/lib/i18n", () => ({ useI18n: () => ({ t: (key: string) => key, tCode: (key: string) => key }) }));
afterEach(() => cleanup());

it("formats the selection as bold from the toolbar", () => {
  const onChange = vi.fn<(value: string) => void>();
  render(<MarkdownBodyEditor id="body" label="Body" value="hello world" onChange={onChange} />);
  const box = screen.getByRole("textbox") as HTMLTextAreaElement;
  box.setSelectionRange(0, 5);
  fireEvent.click(screen.getByRole("button", { name: "content.md_bold" }));
  expect(onChange).toHaveBeenCalledWith("**hello** world");
});

it("switches to a rendered markdown preview", () => {
  render(<MarkdownBodyEditor id="body" label="Body" value={"## Title\n\n**bold**"} onChange={() => {}} />);
  fireEvent.click(screen.getByRole("button", { name: "content.md_preview" }));
  expect(screen.getByTestId("markdown-preview").textContent).toContain("Title");
  expect(screen.getByTestId("markdown-preview").querySelector("strong")?.textContent).toBe("bold");
  expect(screen.queryByRole("textbox")).toBeNull();
});
