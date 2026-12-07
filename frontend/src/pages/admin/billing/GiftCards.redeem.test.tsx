// @vitest-environment jsdom
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { I18nProvider } from "@/lib/i18n";
import { RedeemGiftCardDialog } from "./GiftCards";

let balanceResponse: { status: number; body: unknown } = {
  status: 200,
  body: { status: "active", currency: "EUR", balance: "12.50", expires_at: null },
};
let redeemCalls = 0;

beforeEach(() => {
  redeemCalls = 0;
  balanceResponse = {
    status: 200,
    body: { status: "active", currency: "EUR", balance: "12.50", expires_at: null },
  };
  vi.stubGlobal(
    "fetch",
    vi.fn(async (url: string, init?: RequestInit) => {
      if (url.endsWith("/i18n")) {
        return new Response(JSON.stringify({ languages: [{ code: "en", name: "English" }] }), { status: 200 });
      }
      if (url.includes("/public/gift-cards/balance")) {
        return new Response(JSON.stringify(balanceResponse.body), { status: balanceResponse.status });
      }
      if (url.includes("/client/gift-cards/redeem") && init?.method === "POST") {
        redeemCalls += 1;
        return new Response(JSON.stringify({ currency: "EUR", amount: "12.50" }), { status: 200 });
      }
      return new Response(JSON.stringify({}), { status: 200 });
    }),
  );
});
afterEach(() => {
  cleanup();
  vi.unstubAllGlobals();
});

function openDialog() {
  const qc = new QueryClient({ defaultOptions: { mutations: { retry: false } } });
  render(
    <QueryClientProvider client={qc}>
      <I18nProvider>
        <RedeemGiftCardDialog />
      </I18nProvider>
    </QueryClientProvider>,
  );
  fireEvent.click(screen.getByRole("button", { name: /redeem gift card/i }));
}

describe("RedeemGiftCardDialog balance preview", () => {
  it("previews balance and currency before redeeming", async () => {
    openDialog();
    fireEvent.change(screen.getByLabelText(/code/i), { target: { value: "ABCD-EFGH-JKMN-PQRS" } });
    fireEvent.click(screen.getByTestId("gift-check-before-redeem"));
    await waitFor(() => {
      expect(screen.getByTestId("gift-balance-result")).toBeTruthy();
      expect(screen.getByTestId("gift-balance-currency").textContent).toBe("EUR");
      expect(document.body.textContent).toMatch(/12[.,]50/);
    });
    expect(redeemCalls).toBe(0);
  });

  it("blocks redeem when the card is not active", async () => {
    balanceResponse = {
      status: 200,
      body: { status: "redeemed", currency: "EUR", balance: "0", expires_at: null },
    };
    openDialog();
    fireEvent.change(screen.getByLabelText(/code/i), { target: { value: "ABCD-EFGH-JKMN-PQRS" } });
    fireEvent.click(screen.getByTestId("gift-check-before-redeem"));
    await waitFor(() => expect(screen.getByTestId("gift-not-redeemable")).toBeTruthy());
    const redeem = screen.getByRole("button", { name: /^redeem gift card$/i });
    expect((redeem as HTMLButtonElement).disabled).toBe(true);
    expect(redeemCalls).toBe(0);
  });
});
