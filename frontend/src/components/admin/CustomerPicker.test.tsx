// @vitest-environment jsdom
import { useState } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { MemoryRouter, useLocation } from "react-router";
import { I18nProvider } from "@/lib/i18n";
import { CustomerPicker } from "./CustomerPicker";

globalThis.ResizeObserver ??= class { observe() {} unobserve() {} disconnect() {} } as never;
Element.prototype.scrollIntoView ??= () => {};
const ana = { id: "c9", email: "ana@pelty.test", first_name: "", last_name: "", organization: "", currency: "RON" };
beforeEach(() => {
  vi.stubGlobal("fetch", vi.fn(async (u: string, init?: RequestInit) => {
    if (init?.method === "POST") return new Response(JSON.stringify(ana), { status: 200 });
    if (u.endsWith("/i18n")) return new Response(JSON.stringify({ languages: [] }), { status: 200 });
    return new Response(JSON.stringify({ items: [] }), { status: 200 });
  }));
});
afterEach(() => { cleanup(); vi.unstubAllGlobals(); });

function Harness({ onSubmit, existingOnly }: { onSubmit?: () => void; existingOnly?: boolean }) {
  const [v, setV] = useState("");
  const [currency, setCurrency] = useState("");
  return (
    <form onSubmit={(e) => { e.preventDefault(); onSubmit?.(); }}>
      <CustomerPicker value={v} existingOnly={existingOnly} onChange={(id, c) => { setV(id); setCurrency(c?.currency ?? ""); }} />
      <output>{`${v} ${currency} ${useLocation().pathname}`}</output>
    </form>
  );
}
function open(props: Parameters<typeof Harness>[0], permissions: string[]) {
  const qc = new QueryClient();
  qc.setQueryData(["me"], { id: "u1", permissions });
  render(<QueryClientProvider client={qc}><I18nProvider><MemoryRouter initialEntries={["/admin/invoices"]}><Harness {...props} /></MemoryRouter></I18nProvider></QueryClientProvider>);
  fireEvent.click(screen.getByRole("button"));
}

describe("CustomerPicker", () => {
  it("adds a client from the search text and picks it without leaving the page or sending the form", async () => {
    const onSubmit = vi.fn<() => void>();
    open({ onSubmit }, ["customers.manage"]);
    fireEvent.change(await screen.findByRole("combobox"), { target: { value: "ana@pelty.test" } });
    fireEvent.click(screen.getByRole("button", { name: "Add client" }));
    const email = (await screen.findByLabelText(/email/i, {}, { timeout: 5000 })) as HTMLInputElement;
    expect(email.value).toBe("ana@pelty.test");
    fireEvent.submit(email.closest("form")!);
    await waitFor(() => expect(document.querySelector("output")!.textContent).toBe("c9 RON /admin/invoices"));
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(onSubmit).not.toHaveBeenCalled();
  });

  it("hides Add client without the permission, and where only an existing client makes sense", async () => {
    open({}, ["admin.access"]);
    await screen.findByRole("combobox");
    expect(screen.queryByRole("button", { name: "Add client" })).toBeNull();
    cleanup();
    open({ existingOnly: true }, ["customers.manage"]);
    await screen.findByRole("combobox");
    expect(screen.queryByRole("button", { name: "Add client" })).toBeNull();
  });
});
