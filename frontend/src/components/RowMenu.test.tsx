// @vitest-environment jsdom
import { afterEach, describe, expect, it, vi } from "vitest";
import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { I18nProvider } from "@/lib/i18n";
import { isOverdue } from "@/components/billing/DueDate";
import { Button } from "@/components/ui/button";
import { Dialog, DialogContent, DialogTitle, DialogTrigger } from "@/components/ui/dialog";
import { RowMenu } from "./RowMenu";

afterEach(() => { cleanup(); vi.unstubAllGlobals(); });

describe("RowMenu", () => {
  it("keeps a dialog opened from the menu on screen", async () => {
    vi.stubGlobal("ResizeObserver", class { observe() {} unobserve() {} disconnect() {} });
    vi.stubGlobal("fetch", vi.fn<() => Promise<Response>>(async () => new Response("{}", { status: 200 })));
    render(<QueryClientProvider client={new QueryClient()}><I18nProvider>
      <RowMenu label="VPS" main={<Button>Edit</Button>}>
        <Dialog><DialogTrigger asChild><Button>Stock</Button></DialogTrigger><DialogContent aria-describedby={undefined}><DialogTitle>Stock dialog</DialogTitle><input aria-label="qty" /></DialogContent></Dialog>
      </RowMenu>
    </I18nProvider></QueryClientProvider>);
    expect(screen.queryByText("Stock")).toBeNull();
    fireEvent.click(screen.getByRole("button", { name: "More: VPS" }));
    fireEvent.click(await screen.findByText("Stock"));
    const qty = await screen.findByLabelText("qty");
    qty.focus();
    fireEvent.pointerDown(qty);
    expect(screen.getByText("Stock dialog")).toBeTruthy();
  });
});

describe("isOverdue", () => {
  const now = Date.parse("2026-06-15T00:00:00Z");
  it("flags only unpaid invoices past their due date", () => {
    expect(isOverdue({ status: "unpaid", due_at: "2026-06-14T00:00:00Z" }, now)).toBe(true);
    expect(isOverdue({ status: "unpaid", due_at: "2026-06-16T00:00:00Z" }, now)).toBe(false);
    expect(isOverdue({ status: "paid", due_at: "2026-06-14T00:00:00Z" }, now)).toBe(false);
    expect(isOverdue({ status: "unpaid", due_at: null }, now)).toBe(false);
  });
});
