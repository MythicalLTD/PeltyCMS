// @vitest-environment jsdom
import { useState } from "react";
import { createPortal } from "react-dom";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { SelectField } from "@/components/SelectField";
import type { SelectCreate } from "@/components/ui/create";
import { ApiError } from "@/lib/api";
import { I18nProvider } from "@/lib/i18n";
import { matchOption } from "./select";

globalThis.ResizeObserver ??= class { observe() {} unobserve() {} disconnect() {} } as never;
Element.prototype.scrollIntoView ??= () => {};
beforeEach(() => { vi.stubGlobal("fetch", vi.fn(async () => new Response("{}", { status: 200 }))); });
afterEach(() => { cleanup(); vi.unstubAllGlobals(); });

const COUNTRIES = ["România", "France", "Germany", "Spain", "Italy", "Poland", "Greece", "Austria"];

function Harness({ create, onSubmit }: { create?: SelectCreate; onSubmit?: () => void }) {
  const [v, setV] = useState("France");
  return (
    <I18nProvider>
      <form onSubmit={(e) => { e.preventDefault(); onSubmit?.(); }}>
        <SelectField id="c" label="Country" value={v} onChange={setV} create={create} options={COUNTRIES.map((x) => ({ value: x, label: x }))} />
      </form>
    </I18nProvider>
  );
}
const dialog: SelectCreate["dialog"] = ({ name, onCreated }) => createPortal(
  <form aria-label={`new ${name}`} onSubmit={(e) => { e.preventDefault(); void onCreated("Poland"); }}><button type="submit">Save it</button></form>, document.body);
const trigger = () => document.getElementById("c")!;

describe("matchOption", () => {
  it("matches every word of the label, ignoring accents, and never the id", () => {
    expect(matchOption("x", "romania", ["România"])).toBe(1);
    expect(matchOption("x", "pro vps", ["VPS Pro"])).toBe(1);
    expect(matchOption("abc", "abc", ["VPS Pro"])).toBe(0);
  });
});

describe("Select", () => {
  it("shows the selected label, filters by search and picks with the keyboard", async () => {
    render(<Harness />);
    expect(trigger().textContent).toBe("France");
    fireEvent.click(trigger());
    const search = await screen.findByPlaceholderText("Search…");
    expect(screen.getAllByRole("option")).toHaveLength(8);
    fireEvent.change(search, { target: { value: "roman" } });
    await waitFor(() => expect(screen.getAllByRole("option")).toHaveLength(1));
    fireEvent.keyDown(search, { key: "Enter" });
    await waitFor(() => expect(trigger().textContent).toBe("România"));
  });

  it("opens with the typed letter already searched", async () => {
    render(<Harness />);
    fireEvent.keyDown(trigger(), { key: "g" });
    expect(((await screen.findByPlaceholderText("Search…")) as HTMLInputElement).value).toBe("g");
  });

  it("starts a create from the search text, keeps it on failure and never submits the form around it", async () => {
    const onSubmit = vi.fn<() => void>();
    const run = vi.fn<(name: string) => Promise<string>>().mockRejectedValueOnce(new ApiError(403, "error.forbidden", "no")).mockResolvedValueOnce("Spain");
    render(<Harness onSubmit={onSubmit} create={{ label: "New country", run }} />);
    fireEvent.click(trigger());
    fireEvent.change(await screen.findByPlaceholderText("Search…"), { target: { value: "Atlantis" } });
    fireEvent.click(screen.getByRole("button", { name: "New country" }));
    const name = (await screen.findByLabelText("New country", { selector: "input" })) as HTMLInputElement;
    expect(name.value).toBe("Atlantis");
    fireEvent.keyDown(name, { key: "Enter" });
    await screen.findByRole("alert");
    expect(name.value).toBe("Atlantis");
    fireEvent.keyDown(name, { key: "s", ctrlKey: true });
    await waitFor(() => expect(trigger().textContent).toBe("Spain"));
    expect(run).toHaveBeenCalledTimes(2);
    expect(onSubmit).not.toHaveBeenCalled();
  });

  it("opens the full form with the search text, picks what it saved and keeps its submit to itself", async () => {
    const onSubmit = vi.fn<() => void>();
    render(<Harness onSubmit={onSubmit} create={{ label: "New country", dialog }} />);
    fireEvent.click(trigger());
    fireEvent.change(await screen.findByPlaceholderText("Search…"), { target: { value: "Atlantis" } });
    fireEvent.click(screen.getByRole("button", { name: "New country" }));
    await screen.findByRole("form", { name: "new Atlantis" });
    fireEvent.click(screen.getByText("Save it"));
    await waitFor(() => expect(trigger().textContent).toBe("Poland"));
    expect(screen.queryByText("Save it")).toBeNull();
    expect(onSubmit).not.toHaveBeenCalled();
  });

  it("leaves the choice alone when the new item is not in the list", async () => {
    render(<Harness create={{ label: "New country", run: async () => "Atlantis" }} />);
    fireEvent.click(trigger());
    fireEvent.click(await screen.findByRole("button", { name: "New country" }));
    const name = await screen.findByLabelText("New country", { selector: "input" });
    fireEvent.change(name, { target: { value: "Atlantis" } });
    fireEvent.keyDown(name, { key: "Enter" });
    await waitFor(() => expect(name.isConnected).toBe(false));
    expect(trigger().textContent).toBe("France");
  });
});
