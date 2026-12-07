// @vitest-environment jsdom
import { afterEach, expect, it, vi } from "vitest";
import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { MarkdownBodyEditor } from "@/components/support/MarkdownBodyEditor";

vi.mock("@/lib/i18n", () => ({ useI18n: () => ({ t: (key: string) => key, tCode: (key: string) => key }) }));
afterEach(() => cleanup());

it("article body editor supports markdown toolbar and preview", () => {
  const onChange = vi.fn<(value: string) => void>();
  render(<MarkdownBodyEditor id="art-body" label="content.body" value={"## Steps\n\nClick **Forgot password**."} onChange={onChange} />);
  expect(screen.getByTestId("markdown-body-editor")).toBeTruthy();
  expect(screen.getByRole("toolbar", { name: "content.md_toolbar" })).toBeTruthy();
  fireEvent.click(screen.getByRole("button", { name: "content.md_preview" }));
  expect(screen.getByTestId("markdown-preview").querySelector("strong")?.textContent).toBe("Forgot password");
});
