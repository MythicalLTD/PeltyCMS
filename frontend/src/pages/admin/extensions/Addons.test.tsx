// @vitest-environment jsdom
import { afterEach, describe, expect, it, vi } from "vitest";
import { cleanup, render, screen, within } from "@testing-library/react";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { AdminAddonsPage } from "./Addons";
import type { Addon, AddonMaturity } from "@/lib/addons/addons";

vi.mock("@/lib/i18n", async () => {
  const { default: messages } = await import("../../../../../locales/en.json");
  const translate = (key: string) => (messages as Record<string, string>)[key] ?? key;
  return { useI18n: () => ({ lang: "en", t: translate, tCode: translate }) };
});
vi.mock("./AddonMixins", () => ({ AddonMixinsCard: () => null }));
vi.mock("./AddonPackages", () => ({ UploadAddonButton: () => null, MarketplaceButton: () => null }));

afterEach(() => { cleanup(); vi.unstubAllGlobals(); });

const HINT = "Provider HTTP for this addon is covered by offline mock tests only. Do not treat it as production-ready until sandbox or live verification.";

function addon(id: string, name: string, maturity?: AddonMaturity | null): Addon {
  return {
    id, name, version: "1.0.0", kind: "gateway", engine: "wasm", description: "Test addon", author: "Pelty",
    permissions: [], settings_schema: [], source: "builtin", hash: "abc123def456", status: "enabled",
    installed_version: "1.0.0", integrity_ok: true, maturity,
  };
}

function mount(items: Addon[]) {
  vi.stubGlobal("fetch", vi.fn(async (url: string) => {
    if (url.endsWith("/admin/addons")) return Response.json({ items });
    return Response.json({});
  }));
  const client = new QueryClient({ defaultOptions: { queries: { retry: false, gcTime: 0 } } });
  render(<QueryClientProvider client={client}><AdminAddonsPage embedded /></QueryClientProvider>);
  return client;
}

function cardFor(name: string) {
  const card = screen.getByText(name).closest(".shadow-xs");
  if (!card) throw new Error(`card not found for ${name}`);
  return card as HTMLElement;
}

describe("AdminAddonsPage maturity", () => {
  it("shows mock/sandbox badges with honesty hint, local badge without hint, and hides live", async () => {
    mount([
      addon("addon-mock", "Mock Addon", "mock"),
      addon("addon-sandbox", "Sandbox Addon", "sandbox"),
      addon("addon-local", "Local Addon", "local"),
      addon("addon-live", "Live Addon", "live"),
      addon("addon-plain", "Plain Addon"),
      addon("registrar-cloudflare", "Cloudflare DNS", "mock"),
    ]);

    await screen.findByText("Mock Addon");

    const mockCard = cardFor("Mock Addon");
    expect(within(mockCard).getByText("Mock-tested only")).toBeTruthy();
    expect(within(mockCard).getByText(HINT)).toBeTruthy();

    const sandboxCard = cardFor("Sandbox Addon");
    expect(within(sandboxCard).getByText("Sandbox-verified")).toBeTruthy();
    expect(within(sandboxCard).getByText(HINT)).toBeTruthy();

    const localCard = cardFor("Local Addon");
    expect(within(localCard).getByText("Panel-only")).toBeTruthy();
    expect(within(localCard).queryByText(HINT)).toBeNull();

    const liveCard = cardFor("Live Addon");
    expect(within(liveCard).queryByText("Live-verified")).toBeNull();
    expect(within(liveCard).queryByText(HINT)).toBeNull();

    const plainCard = cardFor("Plain Addon");
    expect(within(plainCard).queryByText(/Mock-tested|Sandbox-verified|Panel-only|Live-verified/)).toBeNull();
    expect(within(plainCard).queryByText(HINT)).toBeNull();

    const cfCard = cardFor("Cloudflare DNS");
    expect(within(cfCard).getByText("Mock-tested only")).toBeTruthy();
    expect(within(cfCard).getByText(HINT)).toBeTruthy();
  });
});
