import { useQuery } from "@tanstack/react-query";
import { api } from "@/lib/api";
import { useModules } from "@/lib/modules";

/** Timed sales (optional `timed_sales` module). */
export interface PublicSale { id: string; name: string; percent: string; product_ids: string[]; group_ids: string[]; ends_at: string }
export interface Sale { id: string; name: string; percent: string; product_ids: string[]; group_ids: string[]; starts_at: string; ends_at: string; enabled: boolean }

/** Admin create/edit form (local datetime-local strings). */
export interface SaleForm {
  name: string;
  percent: string;
  product_ids: string[];
  group_ids: string[];
  starts: string;
  ends: string;
  enabled: boolean;
}

export type SaleStatus = "running" | "scheduled" | "ended" | "off";

/** Running sales; empty while the module is off. */
export function useSales(): PublicSale[] {
  const { enabled } = useModules();
  const on = enabled.has("timed_sales");
  const q = useQuery({ queryKey: ["public", "sales"], queryFn: () => api<{ items: PublicSale[] }>("/public/sales"), enabled: on, staleTime: 60_000 });
  return on ? q.data?.items ?? [] : [];
}

/** Highest running sale for a product (sales never stack), like the server. */
export function saleFor(sales: PublicSale[], productId: string, groupId: string): PublicSale | null {
  let best: PublicSale | null = null;
  for (const s of sales) {
    if ((s.product_ids.includes(productId) || s.group_ids.includes(groupId)) && (!best || Number(s.percent) > Number(best.percent))) best = s;
  }
  return best;
}

/** Lifecycle badge for an admin sale row (mirrors server `active` window). */
export function saleStatus(s: Pick<Sale, "enabled" | "starts_at" | "ends_at">, now = Date.now()): SaleStatus {
  if (!s.enabled) return "off";
  if (Date.parse(s.ends_at) <= now) return "ended";
  return Date.parse(s.starts_at) > now ? "scheduled" : "running";
}

/** Client mirror of the server `SaleInput::check` rules. */
export function saleFormValid(f: SaleForm): boolean {
  const pct = Number(f.percent);
  return f.name.trim().length > 0
    && f.name.length <= 80
    && /^\d{1,2}(\.\d{1,2})?$/.test(f.percent)
    && pct > 0
    && pct <= 95
    && f.product_ids.length + f.group_ids.length > 0
    && !!f.starts
    && !!f.ends
    && new Date(f.ends) > new Date(f.starts);
}

/** Blank form: now → +3 days, 20% off. */
export function blankSaleForm(now = new Date()): SaleForm {
  const end = new Date(now.getTime() + 3 * 86_400_000);
  return {
    name: "",
    percent: "20",
    product_ids: [],
    group_ids: [],
    starts: toLocalInput(now.toISOString()),
    ends: toLocalInput(end.toISOString()),
    enabled: true,
  };
}

/** Duplicate an existing sale into a new form (new window defaults to +3 days). */
export function duplicateSaleForm(s: Sale, now = new Date()): SaleForm {
  const end = new Date(now.getTime() + 3 * 86_400_000);
  return {
    name: s.name,
    percent: String(Number(s.percent)),
    product_ids: [...s.product_ids],
    group_ids: [...s.group_ids],
    starts: toLocalInput(now.toISOString()),
    ends: toLocalInput(end.toISOString()),
    enabled: true,
  };
}

/** Price after `percent` off, as a fixed-decimal string. */
export function salePrice(amount: string, percent: string, decimals = 2): string {
  const v = Number(amount) * (1 - Number(percent) / 100);
  return (Math.round(v * 10 ** decimals) / 10 ** decimals).toFixed(decimals);
}

/** Whole time left, coarse units; null once over. */
export function timeLeft(endsAt: string, now = Date.now()): { d: number; h: number; m: number } | null {
  const ms = new Date(endsAt).getTime() - now;
  if (!(ms > 0)) return null;
  const mins = Math.floor(ms / 60_000);
  return { d: Math.floor(mins / 1440), h: Math.floor((mins % 1440) / 60), m: mins % 60 };
}

const pad2 = (n: number) => String(n).padStart(2, "0");

/** Datetime-local value ↔ RFC 3339 (browser local time). */
export function toLocalInput(iso: string): string {
  const d = new Date(iso);
  return `${d.getFullYear()}-${pad2(d.getMonth() + 1)}-${pad2(d.getDate())}T${pad2(d.getHours())}:${pad2(d.getMinutes())}`;
}
export function fromLocalInput(v: string): string {
  return new Date(v).toISOString();
}
