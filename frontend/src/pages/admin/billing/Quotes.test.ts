import { describe, expect, it } from "vitest";
import { blankQuote, quoteDraftFrom, quotePayload, type QuoteDraft } from "./Quotes";
import type { Quote } from "@/lib/p2";

const draft: QuoteDraft = {
  customer_id: "cust-1",
  currency: "eur",
  subject: " Setup ",
  notes: "n",
  valid_until: "2099-06-01",
  items: [
    { description: " Line A ", quantity: "2", unit_price: "10.00", tax_rate: "19", amount: "20.00" },
    { description: "Line B", quantity: "1", unit_price: "5", tax_rate: "0" },
  ],
};

const quote: Quote = {
  id: "q-1",
  number: "Q-000001",
  customer_id: "cust-9",
  customer_email: "a@example.com",
  currency: "RON",
  subject: "Hosting",
  notes: "ok",
  status: "draft",
  valid_until: "2099-12-31",
  invoice_id: null,
  created_at: "2099-01-01T00:00:00Z",
  subtotal: "15",
  tax_total: "0",
  total: "15",
  items: [{ description: "VPS", quantity: "1", unit_price: "15.00", tax_rate: "0", amount: "15.00" }],
};

describe("quotePayload", () => {
  it("trims text fields and drops computed amounts for PUT/POST bodies", () => {
    expect(quotePayload(draft)).toEqual({
      customer_id: "cust-1",
      currency: "eur",
      subject: "Setup",
      notes: "n",
      valid_until: "2099-06-01",
      items: [
        { description: "Line A", quantity: "2", unit_price: "10.00", tax_rate: "19" },
        { description: "Line B", quantity: "1", unit_price: "5", tax_rate: "0" },
      ],
    });
  });
});

describe("quoteDraftFrom", () => {
  it("maps a draft quote into editable form state without amounts", () => {
    expect(quoteDraftFrom(quote)).toEqual({
      customer_id: "cust-9",
      currency: "RON",
      subject: "Hosting",
      notes: "ok",
      valid_until: "2099-12-31",
      items: [{ description: "VPS", quantity: "1", unit_price: "15.00", tax_rate: "0" }],
    });
  });

  it("keeps only the date part of valid_until for date inputs", () => {
    expect(quoteDraftFrom({ ...quote, valid_until: "2099-12-31T00:00:00Z" }).valid_until).toBe("2099-12-31");
  });

  it("falls back to a blank line when items are empty", () => {
    expect(quoteDraftFrom({ ...quote, items: [] }).items).toEqual([
      { description: "", quantity: "1", unit_price: "0", tax_rate: "0" },
    ]);
  });
});

describe("blankQuote", () => {
  it("starts with one empty line and a future valid_until", () => {
    const b = blankQuote();
    expect(b.customer_id).toBe("");
    expect(b.currency).toBe("EUR");
    expect(b.items).toHaveLength(1);
    expect(b.valid_until).toMatch(/^\d{4}-\d{2}-\d{2}$/);
  });
});
