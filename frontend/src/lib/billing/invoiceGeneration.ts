/** Mirrors `InvoiceGenSettings` / admin invoice generation API. */
export type InvoiceGenSettings = {
  days_before: number;
  domain_days_before: number;
  generate_services: boolean;
  generate_domains: boolean;
  continuous: boolean;
};

export const INVOICE_GEN_DEFAULTS: InvoiceGenSettings = {
  days_before: 7,
  domain_days_before: 14,
  generate_services: true,
  generate_domains: true,
  continuous: true,
};

export function validateInvoiceGen(s: InvoiceGenSettings): boolean {
  return (
    Number.isInteger(s.days_before) &&
    Number.isInteger(s.domain_days_before) &&
    s.days_before >= 0 &&
    s.days_before <= 365 &&
    s.domain_days_before >= 0 &&
    s.domain_days_before <= 365
  );
}

export function parseInvoiceGenDay(raw: string, fallback: number): number {
  const t = raw.trim();
  if (t === "") return fallback;
  const n = Number(t);
  return Number.isFinite(n) ? n : fallback;
}

export function invoiceGenDirty(a: InvoiceGenSettings, b: InvoiceGenSettings): boolean {
  return (
    a.days_before !== b.days_before ||
    a.domain_days_before !== b.domain_days_before ||
    a.generate_services !== b.generate_services ||
    a.generate_domains !== b.generate_domains ||
    a.continuous !== b.continuous
  );
}