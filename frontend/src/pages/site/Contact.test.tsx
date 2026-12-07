// @vitest-environment jsdom
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { MemoryRouter } from "react-router";
import { I18nProvider } from "@/lib/i18n";
import { ContactPage } from "./Contact";

let lastBody: Record<string, string> | null = null;

beforeEach(() => {
  lastBody = null;
  vi.stubGlobal("fetch", vi.fn(async (url: string, init?: RequestInit) => {
    if (url.endsWith("/i18n")) {
      return new Response(JSON.stringify({ languages: [{ code: "en", name: "English" }] }), { status: 200 });
    }
    if (url.includes("/public/contact")) {
      lastBody = init?.body ? JSON.parse(String(init.body)) as Record<string, string> : null;
      return new Response(JSON.stringify({ ok: true }), { status: 200 });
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
          <ContactPage />
        </MemoryRouter>
      </I18nProvider>
    </QueryClientProvider>,
  );
}

describe("ContactPage", () => {
  it("keeps a honeypot field off-screen, aria-hidden, and sends website when filled", async () => {
    wrap();
    const pot = document.getElementById("c-website") as HTMLInputElement | null;
    expect(pot).toBeTruthy();
    expect(pot?.getAttribute("tabIndex")).toBe("-1");
    expect(pot?.getAttribute("autoComplete")).toBe("off");
    expect(pot?.getAttribute("data-lpignore")).toBe("true");
    expect(pot?.getAttribute("data-1p-ignore")).toBe("true");
    expect(pot?.closest("[aria-hidden='true']")).toBeTruthy();
    // Must not use display:none / sr-only (bots skip those; AT must also skip).
    expect(pot?.closest(".sr-only")).toBeNull();
    expect(pot?.style.display).not.toBe("none");
    expect(getComputedStyle(pot!.closest("[aria-hidden='true']")!).display).not.toBe("none");

    fireEvent.change(screen.getByLabelText(/name/i), { target: { value: "Ana" } });
    fireEvent.change(screen.getByLabelText(/email/i), { target: { value: "ana@pelty.test" } });
    fireEvent.change(screen.getByLabelText(/message/i), { target: { value: "Hello" } });
    fireEvent.change(pot!, { target: { value: "http://spam.example" } });
    fireEvent.click(screen.getByRole("button", { name: /send/i }));

    await waitFor(() => {
      expect(lastBody?.website).toBe("http://spam.example");
      expect(lastBody?.name).toBe("Ana");
    });
  });
});
