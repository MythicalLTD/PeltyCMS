// @vitest-environment jsdom
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { MemoryRouter } from "react-router";
import { I18nProvider } from "@/lib/i18n";
import { AccountPage } from "./Account";

let calls: { url: string; method: string; body: unknown }[] = [];
let allowChoice = true;

beforeEach(() => {
  calls = [];
  allowChoice = true;
  vi.stubGlobal("fetch", vi.fn(async (url: string, init?: RequestInit) => {
    const method = init?.method ?? "GET";
    const body = init?.body ? JSON.parse(String(init.body)) : undefined;
    calls.push({ url, method, body });
    if (url.endsWith("/auth/me")) {
      return new Response(JSON.stringify({ id: "u", email: "a@b.c", display_name: "A", locale: "en", email_verified: true, roles: [], permissions: [], csrf_token: "c" }), { status: 200 });
    }
    if (url.endsWith("/i18n")) {
      return new Response(JSON.stringify({ languages: [{ code: "en", name: "English" }, { code: "ro", name: "Română" }] }), { status: 200 });
    }
    if (url.includes("/i18n/")) return new Response(JSON.stringify({}), { status: 200 });
    if (url.endsWith("/public/general")) {
      return new Response(JSON.stringify({ company_name: "Acme", logo_url: "", maintenance: { enabled: false, message: "", redirect_url: "" }, localisation: { default_language: "en", allow_language_choice: allowChoice, date_format: "YYYY-MM-DD", client_date_format: "YYYY-MM-DD", timezone: "UTC", default_country: "US" }, ordering: {}, urls: { terms: "", privacy: "", support: "" }, custom_code: { css: "", head_js: "", footer_js: "" } }), { status: 200 });
    }
    if (url.endsWith("/client/access")) return new Response(JSON.stringify({ owner: true }), { status: 200 });
    if (url.endsWith("/client/email-preferences")) return new Response(JSON.stringify({ invoices: true, services: true, support: true, marketing: false }), { status: 200 });
    if (url.endsWith("/client/login-history")) return new Response(JSON.stringify({ items: [] }), { status: 200 });
    if (url.endsWith("/client/subaccounts")) return new Response(JSON.stringify({ items: [] }), { status: 200 });
    if (url.endsWith("/auth/locale") && method === "PUT") return new Response(null, { status: 204 });
    return new Response(JSON.stringify({}), { status: 200 });
  }));
});
afterEach(() => { cleanup(); vi.unstubAllGlobals(); });
Element.prototype.scrollIntoView ??= () => {};

function wrap() {
  const qc = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  return render(
    <QueryClientProvider client={qc}><I18nProvider><MemoryRouter><AccountPage /></MemoryRouter></I18nProvider></QueryClientProvider>,
  );
}

describe("client account language preference", () => {
  it("persists the preferred language via /auth/locale", async () => {
    wrap();
    const card = await screen.findByTestId("account-language");
    expect(card).toBeTruthy();
    fireEvent.click(screen.getByRole("combobox", { name: "Preferred language" }));
    fireEvent.click(await screen.findByRole("option", { name: "Română" }));
    await waitFor(() => expect(calls.some((c) => c.url.endsWith("/auth/locale") && c.method === "PUT" && (c.body as { locale?: string })?.locale === "ro")).toBe(true));
  });

  it("hides the language card when language choice is disabled", async () => {
    allowChoice = false;
    wrap();
    await screen.findByText(/Users who can access your account/i);
    await waitFor(() => expect(screen.queryByTestId("account-language")).toBeNull());
  });
});
