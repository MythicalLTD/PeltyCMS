// @vitest-environment jsdom
import { afterEach, describe, expect, it, vi } from "vitest";
import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { MemoryRouter } from "react-router";
import { I18nProvider } from "@/lib/i18n";
import { ImpersonationBanner } from "./ImpersonationBanner";

afterEach(() => {
  cleanup();
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
});

function mount(active: boolean) {
  const assign = vi.fn<(url: string) => void>();
  vi.stubGlobal("location", { ...window.location, assign });
  let stopCalled = false;
  vi.stubGlobal("fetch", vi.fn<(input: RequestInfo | URL, init?: RequestInit) => Promise<Response>>(async (u, init) => {
    const url = String(u);
    if (url.endsWith("/i18n")) return new Response(JSON.stringify({ languages: [] }), { status: 200 });
    if (url.includes("/auth/me")) {
      return new Response(JSON.stringify({
        id: "u1",
        email: "client@example.com",
        display_name: "Client",
        locale: "en",
        email_verified: true,
        mfa_enabled: false,
        avatar_version: null,
        roles: ["customer"],
        permissions: [],
        csrf_token: "csrf",
      }), { status: 200 });
    }
    if (url.includes("/auth/impersonation/stop")) {
      stopCalled = init?.method === "POST";
      return new Response(JSON.stringify({ redirect: "/admin/customers/c1", restored: true }), { status: 200 });
    }
    if (url.includes("/auth/impersonation")) {
      return new Response(JSON.stringify(active
        ? { active: true, admin_email: "admin@example.com", customer_id: "c1", return_path: "/admin/customers/c1" }
        : { active: false }), { status: 200 });
    }
    return new Response("{}", { status: 404 });
  }));
  const qc = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  render(
    <QueryClientProvider client={qc}>
      <I18nProvider>
        <MemoryRouter>
          <ImpersonationBanner sticky />
        </MemoryRouter>
      </I18nProvider>
    </QueryClientProvider>,
  );
  return { assign, wasStopPosted: () => stopCalled };
}

describe("ImpersonationBanner", () => {
  it("hides when not impersonating", async () => {
    mount(false);
    await waitFor(() => expect(screen.queryByTestId("impersonation-banner")).toBeNull());
  });

  it("shows exit control and returns to admin", async () => {
    const { assign, wasStopPosted } = mount(true);
    await waitFor(() => expect(screen.getByTestId("impersonation-banner")).toBeTruthy());
    expect(screen.getByText(/client@example.com/)).toBeTruthy();
    expect(screen.getByText(/admin@example.com/)).toBeTruthy();
    fireEvent.click(screen.getByTestId("impersonation-stop"));
    await waitFor(() => expect(assign).toHaveBeenCalledWith("/admin/customers/c1"));
    expect(wasStopPosted()).toBe(true);
  });
});
