/** Customer credit balance helpers. Amounts are decimal strings; never parsed to floats for comparison. */
export interface CreditBalance { currency: string; amount: string }
export interface CreditEntry { id: string; currency: string; amount: string; kind: string; invoice_id: string | null; note: string; created_at: string }
export interface CreditState {
  balances: CreditBalance[]
  entries: CreditEntry[]
  /** Client preference (own toggle). */
  auto_apply_credit?: boolean
  /** Preference or global Automatic Credit Use. */
  auto_apply_effective?: boolean
}

/** Whether the pay form should default the apply-credit checkbox on. */
export function applyCreditDefault(available: string, balance: string, prefer: boolean): boolean {
  return prefer && cmpDec(available, "0") > 0 && cmpDec(balance, "0") > 0
}

/** WHMCS-style staff adjustment: add or remove a positive amount with a reason. */
export type CreditAction = "add" | "remove";

export const CREDIT_REASON_MAX = 500;

/** WHMCS-style staff adjustment: add or remove a positive amount with a reason. */
export type CreditAction = "add" | "remove";

export const CREDIT_REASON_MAX = 500;

const DEC = /^-?\d+(\.\d+)?$/;
const POS = /^\d+(?:\.\d+)?$/;

const decNeg = (s: string) => s.startsWith("-");
const decNorm = (s: string) => {
  const [i = "", f = ""] = s.replace(/^-/, "").split(".");
  return { i: i.replace(/^0+(?=\d)/, ""), f: f.replace(/0+$/, "") };
};
const decZero = (n: { i: string; f: string }) => n.i === "0" && n.f === "";

/** Compare two decimal strings exactly: -1, 0 or 1. */
export function cmpDec(a: string, b: string): number {
  if (!DEC.test(a) || !DEC.test(b)) throw new Error("not a decimal");
  const na = decNorm(a), nb = decNorm(b);
  const sa = decZero(na) ? 0 : decNeg(a) ? -1 : 1, sb = decZero(nb) ? 0 : decNeg(b) ? -1 : 1;
  if (sa !== sb) return sa < sb ? -1 : 1;
  if (sa === 0) return 0;
  let c = na.i.length !== nb.i.length ? (na.i.length < nb.i.length ? -1 : 1) : na.i < nb.i ? -1 : na.i > nb.i ? 1 : 0;
  if (c === 0) {
    const w = Math.max(na.f.length, nb.f.length);
    const fa = na.f.padEnd(w, "0"), fb = nb.f.padEnd(w, "0");
    c = fa < fb ? -1 : fa > fb ? 1 : 0;
  }
  return sa < 0 ? -c : c;
}

/** Available credit in a currency ("0" when none). */
export function creditIn(state: CreditState | undefined, currency: string): string {
  return state?.balances.find((b) => b.currency === currency)?.amount ?? "0";
}

/** What applying credit would pay now: the smaller of credit and the invoice balance. */
export function applicable(credit: string, balance: string): string {
  if (cmpDec(credit, "0") <= 0 || cmpDec(balance, "0") <= 0) return "0";
  return cmpDec(credit, balance) < 0 ? credit : balance;
}

/** A signed staff adjustment amount: non-zero, at most `exp` decimals. */
export function isAdjustment(s: string, exp = 2): boolean {
  const m = /^-?\d+(?:\.(\d+))?$/.exec(s.trim());
  return !!m && (m[1]?.length ?? 0) <= exp && cmpDec(s.trim(), "0") !== 0;
}

/** Positive amount for add/remove (WHMCS style). */
export function isPositiveAmount(s: string, exp = 2): boolean {
  const t = s.trim();
  const m = /^(\d+)(?:\.(\d+))?$/.exec(t);
  return !!m && (m[2]?.length ?? 0) <= exp && POS.test(t) && cmpDec(t, "0") > 0;
}

/** Required reason for a credit adjustment (WHMCS description). */
export function isReason(s: string, max = CREDIT_REASON_MAX): boolean {
  const t = s.trim();
  return t.length > 0 && [...t].length <= max;
}

/** Body for `POST /admin/customers/{id}/credit`. */
export function adjustPayload(currency: string, amount: string, action: CreditAction, reason: string) {
  return { currency: currency.trim().toUpperCase(), amount: amount.trim(), action, note: reason.trim() };
}

/** Optional apply-credit amount: empty means “as much as possible”. */
export function applyCreditBody(amount: string): { amount?: string } {
  const t = amount.trim();
  return t ? { amount: t } : {};
}

/** Apply amount is valid when empty (full) or a positive decimal ≤ available. */
export function isApplyAmount(amount: string, available: string, exp = 2): boolean {
  const t = amount.trim();
  if (!t) return true;
  if (!isPositiveAmount(t, exp)) return false;
  return cmpDec(t, available) <= 0;
}

/** Ledger line label: prefer the staff reason, else a translated kind. */
export function creditKindLabel(kind: string, note: string, tCode: (k: string) => string): string {
  if (note.trim()) return note.trim();
  const key = `credit.kind.${kind}`;
  const labeled = tCode(key);
  return labeled === key ? kind : labeled;
}

export const pdfUrl = (scope: "client" | "admin", id: string) => `/api/v1/${scope}/invoices/${id}/pdf`;
/** Positive decimal for a partial apply amount (at most `exp` fractional digits). */
/** Optional apply-credit body: empty means “as much as credit and the invoice allow”. */
