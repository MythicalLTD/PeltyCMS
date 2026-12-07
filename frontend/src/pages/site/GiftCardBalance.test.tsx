// @vitest-environment jsdom
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { MemoryRouter } from "react-router";
import { I18nProvider } from "@/lib/i18n";
import { GiftCardBalanceBox } from "./GiftCardBalance";

let balanceResponse: { status: number; body: unknown } = { status: 404, body: { error: { code: "error.gift_card_invalid" } } };
let submittedCode = "";

beforeEach(() => {
  balanceResponse = { status: 404, body: { error: { code: "error.gift_card_invalid" } } };
  submittedCode = "";
  vi.stubGlobal("fetch", vi.fn(async (url: string, init?: RequestInit) => {
    if (url.endsWith("/i18n")) {
      return new Response(JSON.stringify({ languages: [{ code: "en", name: "English" }] }), { status: 200 });
    }
    if (url.includes("/public/gift-cards/balance")) {
      const submitted = init?.body ? JSON.parse(String(init.body)) as { code: string } : { code: "" };
      submittedCode = submitted.code;
      return new Response(JSON.stringify(balanceResponse.body), { status: balanceResponse.status });
    }
    return new Response(JSON.stringify({}), { status: 200 });
  }));
});
afterEach(() => { cleanup(); vi.unstubAllGlobals(); });

function wrap() {
  const qc = new QueryClient({ defaultOptions: { mutations: { retry: false } } });
  return render(
    <QueryClientProvider client={qc}>
      <I18nProvider>
        <MemoryRouter>
          <GiftCardBalanceBox inputId="gift-test-code" />
        </MemoryRouter>
      </I18nProvider>
    </QueryClientProvider>,
  );
}

describe("GiftCardBalanceBox", () => {
  it("shows balance for a valid code without redeeming", async () => {
    balanceResponse = {
      status: 200,
      body: { status: "active", currency: "EUR", balance: "25.00", expires_at: null },
    };
    wrap();
    fireEvent.change(screen.getByLabelText(/gift card code|code/i), { target: { value: "ABCD-EFGH-JKMN-PQRS" } });
    fireEvent.click(screen.getByRole("button", { name: /check balance|check/i }));
    await waitFor(() => {
      expect(submittedCode).toBe("ABCD-EFGH-JKMN-PQRS");
      expect(document.body.textContent).toMatch(/25[.,]00/);
    });
    expect(document.body.textContent).toMatch(/ready to use/i);
  });

  it("shows the same error for unknown codes", async () => {
    wrap();
    fireEvent.change(screen.getByLabelText(/gift card code|code/i), { target: { value: "ABCD-EFGH-JKMN-PQRS" } });
    fireEvent.click(screen.getByRole("button", { name: /check balance|check/i }));
    await waitFor(() => {
      expect(document.body.textContent?.toLowerCase()).toMatch(/not valid|invalid/);
    });
  });

  it("clears the result when the code field changes", async () => {
    balanceResponse = {
      status: 200,
      body: { status: "active", currency: "EUR", balance: "10.00", expires_at: null },
    };
    wrap();
    const input = screen.getByLabelText(/gift card code|code/i);
    fireEvent.change(input, { target: { value: "ABCD-EFGH-JKMN-PQRS" } });
    fireEvent.click(screen.getByRole("button", { name: /check balance|check/i }));
    await waitFor(() => expect(document.body.textContent).toMatch(/10[.,]00/));
    fireEvent.change(input, { target: { value: "ABCD-EFGH-JKMN-PQRX" } });
    await waitFor(() => expect(document.body.textContent).not.toMatch(/10[.,]00/));
  });
});
import { ApiError } from "@/lib/api";
import { giftBalanceError, normalizeGiftCode } from "@/lib/billing/giftBalance";
let balanceResponse: { status: number; body: unknown } = {
  status: 404,
  body: { error: { code: "error.gift_card_invalid" } },
};
  vi.stubGlobal(
    "fetch",
    vi.fn(async (url: string, init?: RequestInit) => {
      if (url.endsWith("/i18n")) {
        return new Response(JSON.stringify({ languages: [{ code: "en", name: "English" }] }), { status: 200 });
      }
      if (url.includes("/public/gift-cards/balance")) {
        const submitted = init?.body ? (JSON.parse(String(init.body)) as { code: string }) : { code: "" };
        submittedCode = submitted.code;
        return new Response(JSON.stringify(balanceResponse.body), { status: balanceResponse.status });
      }
      return new Response(JSON.stringify({}), { status: 200 });
    }),
afterEach(() => {
  cleanup();
  vi.unstubAllGlobals();
describe("normalizeGiftCode", () => {
  it("uppercases and groups", () => {
    expect(normalizeGiftCode("abcd efgh-jkmn pqrs")).toBe("ABCD-EFGH-JKMN-PQRS");
function giftT(k: string) {
  return k;
function giftTCode(c: string) {
  return c;
describe("giftBalanceError", () => {
  it("maps 404 to invalid", () => {
    expect(giftBalanceError(new ApiError(404, "error.not_found", "x"), giftT as never, giftTCode)).toBe(
      "error.gift_card_invalid",
    );
  it("maps rate limits via code", () => {
    expect(giftBalanceError(new ApiError(429, "error.rate_limited", "x"), giftT as never, giftTCode)).toBe(
      "error.rate_limited",
    );
  it("shows balance and currency for a valid code", async () => {
    fireEvent.click(screen.getByRole("button", { name: /check/i }));
    expect(screen.getByTestId("gift-balance-currency").textContent).toBe("EUR");
    fireEvent.click(screen.getByRole("button", { name: /check/i }));
    fireEvent.click(screen.getByRole("button", { name: /check/i }));
