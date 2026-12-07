/** Storefront/client display currency: local cache + host `pelty_currency` cookie. */
import { useQuery } from "@tanstack/react-query";
import { api } from "@/lib/api";

export const CURRENCY_KEY = "pelty.currency";

export interface CurrencyInfo {
  code: string;
  exponent: number;
  rate: string;
  is_default: boolean;
  prefix: string;
  suffix: string;
  decimal_sep?: string;
  thousands_sep?: string;
}

export interface CurrenciesResponse {
  items: CurrencyInfo[];
  preferred?: string | null;
}

export function readStoredCurrency(storage: Pick<Storage, "getItem"> = localStorage): string | null {
  try {
    return storage.getItem(CURRENCY_KEY);
  } catch {
    return null;
  }
}

/** Remember the pick locally and ask the API to set the durable cookie. */
export async function persistCurrency(code: string, storage: Pick<Storage, "setItem"> = localStorage): Promise<string> {
  const c = code.trim().toUpperCase();
  try {
    storage.setItem(CURRENCY_KEY, c);
  } catch { /* private mode */ }
  try {
    await api<{ code: string }>("/currencies/preference", { method: "PUT", body: { code: c } });
  } catch { /* cookie is best-effort for guests */ }
  return c;
}

export function useCurrencies() {
  return useQuery({
    queryKey: ["currencies"],
    queryFn: () => api<CurrenciesResponse>("/currencies"),
    staleTime: 60_000,
  });
}

/** Format with the currency row's prefix/suffix (host display format), else Intl. */
export function formatWithCurrency(amount: string, c: CurrencyInfo | undefined, lang: string, fallbackCode: string): string {
  const code = c?.code ?? fallbackCode;
  if (c && (c.prefix || c.suffix || c.decimal_sep || c.thousands_sep)) {
    const n = Number(amount);
    if (!Number.isFinite(n)) return `${amount}${c.suffix || ` ${code}`}`;
    const exp = Math.max(0, c.exponent ?? 2);
    const neg = n < 0;
    const fixed = Math.abs(n).toFixed(exp);
    const [rawInt, frac = ""] = fixed.split(".");
    const int = rawInt ?? "0";
    const thou = c.thousands_sep ?? ",";
    const dec = c.decimal_sep ?? ".";
    let grouped = "";
    for (let i = 0; i < int.length; i++) {
      if (i > 0 && (int.length - i) % 3 === 0) grouped += thou;
      grouped += int[i]!;
    }
    const num = frac ? `${grouped}${dec}${frac}` : grouped;
    return `${neg ? "-" : ""}${c.prefix}${num}${c.suffix}`;
  }
  try {
    return new Intl.NumberFormat(lang, { style: "currency", currency: code }).format(amount as unknown as number);
  } catch {
    return `${amount} ${code}`;
  }
}
