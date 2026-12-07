// @vitest-environment jsdom
import { afterEach, describe, expect, it, vi } from "vitest";
import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { MemoryRouter } from "react-router";
import { ClientDocumentsPanel } from "./ClientDocumentsPanel";

vi.mock("@/components/plugin-ui/AddonSlots", () => ({ useRowActionsColumn: () => null }));

vi.mock("@/lib/i18n", async () => {
  const { default: messages } = await import("../../../../locales/en.json");
  const translate = (key: string, vars?: Record<string, string>) => {
    let s = (messages as Record<string, string>)[key] ?? key;
    if (vars) for (const [k, v] of Object.entries(vars)) s = s.replace(`{${k}}`, v);
    return s;
  };
  return { useI18n: () => ({ lang: "en", t: translate, tCode: translate }) };
});

afterEach(() => {
  cleanup();
  vi.unstubAllGlobals();
});
globalThis.ResizeObserver ??= class {
  observe() {}
  unobserve() {}
  disconnect() {}
} as never;

const doc = {
  id: "d1",
  customer_id: "c1",
  uploaded_by: null,
  title: "Agreement",
  description: "",
  filename: "msa.pdf",
  content_type: "application/pdf",
  size_bytes: 1200,
  admin_only: false,
  scan_status: "skipped" as const,
  created_at: "2026-01-01T00:00:00Z",
};

function mount(staff = false) {
  const client = new QueryClient({ defaultOptions: { queries: { retry: false, gcTime: 0 } } });
  client.setQueryData(["me"], { id: "u1", permissions: ["customers.manage"], csrf_token: "csrf" });
  const fetcher = vi.fn(async (url: string, init?: RequestInit) => {
    if (url.includes("/documents") && (!init?.method || init.method === "GET")) {
      return Response.json({ items: [doc] });
    }
    if (init?.method === "GET" && url.includes("/documents/d1")) {
      return new Response("%PDF-test", { status: 200, headers: { "content-type": "application/pdf" } });
    }
    return Response.json({ ok: true });
  });
  vi.stubGlobal("fetch", fetcher);
  const createElement = vi.spyOn(document, "createElement");
  render(
    <QueryClientProvider client={client}>
      <MemoryRouter initialEntries={[staff ? "/admin/customers/c1" : "/documents"]}>
        <ClientDocumentsPanel customerId={staff ? "c1" : undefined} />
      </MemoryRouter>
    </QueryClientProvider>,
  );
  return { fetcher, createElement };
}

describe("ClientDocumentsPanel", () => {
  it("exposes a labelled document region and session-backed download", async () => {
    const { fetcher } = mount(false);
    await screen.findByRole("region", { name: "Files" });
    expect(await screen.findAllByText("Agreement")).toHaveLength(2);
    fireEvent.click(screen.getAllByRole("button", { name: "Download Agreement" })[0]!);
    await waitFor(() => expect(fetcher).toHaveBeenCalledWith("/api/v1/client/documents/d1", expect.objectContaining({ credentials: "same-origin" })));
  });

  it("renders staff scan column and admin-only checkbox labels", async () => {
    mount(true);
    expect((await screen.findAllByText("Not scanned")).length).toBeGreaterThan(0);
    expect(screen.getAllByRole("checkbox", { name: "Staff-only visibility for Agreement" })[0]).toBeTruthy();
  });
});