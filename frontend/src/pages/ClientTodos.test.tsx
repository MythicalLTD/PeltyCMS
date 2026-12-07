// @vitest-environment jsdom
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { MemoryRouter } from "react-router";
import { I18nProvider } from "@/lib/i18n";
import { ClientTodos } from "./Dashboard";
import type { ClientTodo } from "@/lib/client/todos";

let calls: { url: string; method: string; body: unknown }[] = [];

beforeEach(() => {
  calls = [];
  vi.stubGlobal("fetch", vi.fn(async (url: string, init?: RequestInit) => {
    calls.push({
      url: String(url),
      method: init?.method ?? "GET",
      body: init?.body ? JSON.parse(String(init.body)) : undefined,
    });
    if (String(url).endsWith("/i18n")) {
      return new Response(JSON.stringify({ languages: [{ code: "en", name: "English" }] }), { status: 200 });
    }
    return new Response(JSON.stringify({ ok: true }), { status: 200 });
  }));
});
afterEach(() => {
  cleanup();
  vi.unstubAllGlobals();
});

function wrap(ui: React.ReactNode) {
  const qc = new QueryClient({ defaultOptions: { queries: { retry: false }, mutations: { retry: false } } });
  return render(
    <QueryClientProvider client={qc}>
      <I18nProvider>
        <MemoryRouter>{ui}</MemoryRouter>
      </I18nProvider>
    </QueryClientProvider>,
  );
}

const items: ClientTodo[] = [
  { kind: "unverified_email", id: "u1", title: "", href: "/verify-email" },
  { kind: "unpaid_invoice", id: "i1", title: "INV-1", href: "/invoices/i1" },
];

describe("ClientTodos", () => {
  it("shows empty state when there is nothing left to do", async () => {
    wrap(<ClientTodos items={[]} />);
    expect(await screen.findByText(/caught up/i)).toBeTruthy();
    expect(screen.queryByTestId("todos-loading")).toBeNull();
  });

  it("shows loading copy before the first payload", async () => {
    wrap(<ClientTodos items={undefined} loading />);
    expect(await screen.findByTestId("todos-loading")).toBeTruthy();
  });

  it("dismisses a row via the API and hides it optimistically", async () => {
    wrap(<ClientTodos items={items} />);
    expect(await screen.findByTestId("todo-unpaid_invoice")).toBeTruthy();
    fireEvent.click(screen.getByTestId("todo-dismiss-unpaid_invoice"));
    await waitFor(() => {
      expect(screen.queryByTestId("todo-unpaid_invoice")).toBeNull();
    });
    expect(calls.some((c) => c.url.endsWith("/client/dashboard/todos/dismiss") && c.method === "POST")).toBe(true);
    expect(calls.find((c) => c.url.endsWith("/client/dashboard/todos/dismiss"))?.body).toEqual({
      kind: "unpaid_invoice",
      id: "i1",
    });
  });
});
