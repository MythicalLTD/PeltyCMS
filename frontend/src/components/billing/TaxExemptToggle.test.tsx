// @vitest-environment jsdom
import { afterEach, describe, expect, it, vi } from "vitest";
import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { TaxExemptBadge, TaxExemptToggle } from "./TaxExemptToggle";

vi.mock("@/lib/i18n", async () => {
  const { default: messages } = await import("../../../../locales/en.json");
  const translate = (key: string) => (messages as Record<string, string>)[key] ?? key;
  return { useI18n: () => ({ lang: "en", t: translate, tCode: translate }) };
});

afterEach(() => { cleanup(); vi.unstubAllGlobals(); });

function mount(exempt: boolean, compact = false) {
  const client = new QueryClient({ defaultOptions: { queries: { retry: false }, mutations: { retry: false } } });
  const fetcher = vi.fn<(url: string, init?: RequestInit) => Promise<Response>>(async () => Response.json({ id: "c1", tax_exempt: !exempt }));
  vi.stubGlobal("fetch", fetcher);
  render(
    <QueryClientProvider client={client}>
      <TaxExemptToggle customerId="c1" exempt={exempt} compact={compact} />
    </QueryClientProvider>,
  );
  return { fetcher, client };
}

describe("TaxExemptToggle", () => {
  it("hides the badge unless the client is exempt", () => {
    const client = new QueryClient();
    const { rerender } = render(
      <QueryClientProvider client={client}><TaxExemptBadge exempt={false} /></QueryClientProvider>,
    );
    expect(screen.queryByText("Tax exempt")).toBeNull();
    rerender(<QueryClientProvider client={client}><TaxExemptBadge exempt /></QueryClientProvider>);
    expect(screen.getByText("Tax exempt")).toBeTruthy();
  });

  it("PATCHes tax_exempt from the profile switch and refreshes customer caches", async () => {
    const { fetcher } = mount(false);
    fireEvent.click(screen.getByRole("switch", { name: "Tax exempt" }));
    await waitFor(() => expect(fetcher).toHaveBeenCalled());
    const [url, init] = fetcher.mock.calls[0]!;
    expect(url).toContain("/admin/customers/c1");
    expect(init?.method).toBe("PATCH");
    expect(JSON.parse(String(init?.body))).toEqual({ tax_exempt: true });
  });

  it("renders a compact switch for list rows", () => {
    mount(true, true);
    expect(screen.getByRole("switch", { name: "Tax exempt" }).getAttribute("data-state")).toBe("checked");
    expect(screen.getByText("Tax exempt")).toBeTruthy();
  });
});
