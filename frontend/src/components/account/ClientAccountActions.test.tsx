// @vitest-environment jsdom
import { afterEach, describe, expect, it, vi } from "vitest";
import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { MemoryRouter } from "react-router";
import { I18nProvider } from "@/lib/i18n";
import { ClientAccountActions } from "./ClientAccountActions";

afterEach(() => {
  cleanup();
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
});

function mount() {
  const assign = vi.fn<(url: string) => void>();
  vi.stubGlobal("location", { ...window.location, assign });
  const loginAsCalls: string[] = [];
  const fetch = vi.fn<(input: RequestInfo | URL, init?: RequestInit) => Promise<Response>>(async (u, init) => {
    const url = String(u);
    if (url.endsWith("/i18n")) return new Response(JSON.stringify({ languages: [] }), { status: 200 });
    if (url.includes("/login-as")) {
      loginAsCalls.push(init?.method ?? "");
      return new Response(JSON.stringify({ csrf_token: "csrf", redirect: "/dashboard" }), { status: 200 });
    }
    return new Response("{}", { status: 404 });
  });
  vi.stubGlobal("fetch", fetch);
  const qc = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  render(
    <QueryClientProvider client={qc}>
      <I18nProvider>
        <MemoryRouter>
          <ClientAccountActions customerId="c1" />
        </MemoryRouter>
      </I18nProvider>
    </QueryClientProvider>,
  );
  return { assign, loginAsCalls };
}

describe("ClientAccountActions login-as", () => {
  it("confirms before signing in as the client", async () => {
    const { assign, loginAsCalls } = mount();
    fireEvent.click(screen.getByTestId("login-as-client"));
    expect(loginAsCalls).toEqual([]);
    const dialog = await screen.findByRole("alertdialog");
    fireEvent.click(within(dialog).getByRole("button", { name: /sign in as client/i }));
    await waitFor(() => expect(assign).toHaveBeenCalledWith("/dashboard"));
    expect(loginAsCalls).toEqual(["POST"]);
  });
});
