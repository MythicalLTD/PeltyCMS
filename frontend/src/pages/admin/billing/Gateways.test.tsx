// @vitest-environment jsdom
import { afterEach, describe, expect, it, vi } from "vitest";
import { cleanup, render, screen, within } from "@testing-library/react";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { MemoryRouter } from "react-router";
import { AdminGatewaysPage, type Gateway, type GatewayMaturity } from "./Gateways";

vi.mock("@/lib/i18n", async () => {
  const { default: messages } = await import("../../../../../locales/en.json");
  const translate = (key: string) => (messages as Record<string, string>)[key] ?? key;
  return { useI18n: () => ({ lang: "en", t: translate, tCode: translate }) };
});
vi.mock("@/lib/addons/plugins", () => ({ usePluginRenderSlots: () => [] }));
vi.mock("@/components/billing/GatewayRulesForm", () => ({ GatewayRulesForm: () => null }));
vi.mock("@/components/billing/BankTransferSettings", () => ({ BankTransferSettings: () => null }));

afterEach(() => { cleanup(); vi.unstubAllGlobals(); });

const HINT = "Provider calls are covered by offline mock HTTP tests only. Do not treat this gateway as production-ready until it has been verified against the provider sandbox or live account.";

function gw(id: string, name: string, maturity?: GatewayMaturity): Gateway {
  return {
    id, kind: "stripe", name, custom: false, enabled: true, capabilities: { charge: true },
    maturity, config: {}, secrets: {}, settings: [], currencies: ["EUR"], webhook_path: `/webhooks/${id}`,
  };
}

function mount(items: Gateway[]) {
  vi.stubGlobal("fetch", vi.fn(async (url: string) => {
    if (url.includes("/admin/gateways/deliveries")) return Response.json({ items: [] });
    if (url.endsWith("/admin/gateways")) return Response.json({ items });
    return Response.json({});
  }));
  const client = new QueryClient({ defaultOptions: { queries: { retry: false, gcTime: 0 } } });
  render(
    <QueryClientProvider client={client}>
      <MemoryRouter initialEntries={["/admin/gateways"]}>
        <AdminGatewaysPage />
      </MemoryRouter>
    </QueryClientProvider>,
  );
  return client;
}

describe("AdminGatewaysPage maturity", () => {
  it("shows mock/sandbox badges with honesty hint, local badge without hint, and hides live", async () => {
    mount([
      gw("gw-mock", "Mock Pay", "mock"),
      gw("gw-sandbox", "Sandbox Pay", "sandbox"),
      gw("gw-local", "Local Pay", "local"),
      gw("gw-live", "Live Pay", "live"),
      gw("gw-plain", "Plain Pay"),
    ]);

    const mockCard = await screen.findByTestId("gateway-gw-mock");
    expect(within(mockCard).getByText("Mock-tested only")).toBeTruthy();
    expect(within(mockCard).getByText(HINT)).toBeTruthy();

    const sandboxCard = screen.getByTestId("gateway-gw-sandbox");
    expect(within(sandboxCard).getByText("Sandbox-verified")).toBeTruthy();
    expect(within(sandboxCard).getByText(HINT)).toBeTruthy();

    const localCard = screen.getByTestId("gateway-gw-local");
    expect(within(localCard).getByText("Panel-only")).toBeTruthy();
    expect(within(localCard).queryByText(HINT)).toBeNull();

    const liveCard = screen.getByTestId("gateway-gw-live");
    expect(within(liveCard).queryByText("Live-verified")).toBeNull();
    expect(within(liveCard).queryByText(HINT)).toBeNull();

    const plainCard = screen.getByTestId("gateway-gw-plain");
    expect(within(plainCard).queryByText(/Mock-tested|Sandbox-verified|Panel-only|Live-verified/)).toBeNull();
    expect(within(plainCard).queryByText(HINT)).toBeNull();
  });

  it("renders PayU sandbox maturity from vendored addon.json", async () => {
    mount([gw("payu", "PayU", "sandbox")]);
    const card = await screen.findByTestId("gateway-payu");
    expect(within(card).getByText("Sandbox-verified")).toBeTruthy();
    expect(within(card).getByText(HINT)).toBeTruthy();
  });
});
function gw(
  id: string,
  name: string,
  maturity?: GatewayMaturity,
  capabilities: Gateway["capabilities"] = { checkout: true },
): Gateway {
    id, kind: id, name, custom: false, enabled: true, capabilities,
  it("shows Stripe sandbox maturity and payment capability badges", async () => {
      gw("stripe", "Stripe", "sandbox", {
        checkout: true,
        webhooks: true,
        refunds: true,
        recurring: true,
      }),
    const card = await screen.findByTestId("gateway-stripe");
    for (const label of ["Checkout", "Webhooks", "Refunds", "Recurring"]) {
      expect(within(card).getByText(label)).toBeTruthy();
    }
  it("shows GoCardless sandbox maturity and payment capability badges", async () => {
      gw("gocardless", "GoCardless", "sandbox", {
    const card = await screen.findByTestId("gateway-gocardless");
