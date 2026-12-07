export interface PaymentMethod {
  id: string;
  customer_id: string;
  gateway: string;
  brand: string;
  last4: string;
  exp_month: number;
  exp_year: number;
  is_default: boolean;
  created_at: string;
}
export interface AutopayAttempt {
  id: string;
  invoice_id: string;
  payment_id: string | null;
  attempt: number;
  status: "processing" | "succeeded" | "pending" | "declined" | "error";
  error: string | null;
  next_retry: string | null;
  created_at: string;
}
export interface MethodsOverview {
  methods: PaymentMethod[];
  auto_pay: boolean;
  gateways: string[];
  attempts: AutopayAttempt[];
}
export interface AutopaySettings {
  enabled: boolean;
  /** Offsets from due date (negative = before due). */
  retry_days: number[];
  /** WHMCS "Process Days Before Due". */
  process_days_before_due: number;
  /** WHMCS "Attempt Only Once". */
  attempt_only_once: boolean;
  /** WHMCS "Retry Every Week For" (0 = custom retry_days). */
  retry_every_week_for: number;
  /** WHMCS "CC Expiry Notices Date" (0 = any day). */
  cc_expiry_notice_day: number;
  /** Max invoices charged per daily run. */
  max_per_run: number;
  /** Minutes before a stuck `processing` attempt is reclaimed. */
  processing_timeout_minutes: number;
}

/** Preview attempt offsets from WHMCS Payment Capture fields. */
export function captureSchedule(s: Pick<AutopaySettings, "process_days_before_due" | "attempt_only_once" | "retry_every_week_for" | "retry_days">): number[] {
  const first = -(Number.isFinite(s.process_days_before_due) ? Math.max(0, s.process_days_before_due) : 0);
  if (s.attempt_only_once) return [first];
  const weeks = Number.isFinite(s.retry_every_week_for) ? Math.max(0, s.retry_every_week_for) : 0;
  if (weeks > 0) return Array.from({ length: weeks + 1 }, (_, i) => first + 7 * i);
  const custom = (s.retry_days ?? []).filter((d) => Number.isFinite(d));
  if (custom.length) return [...new Set(custom)].toSorted((a, b) => a - b);
  return Array.from({ length: 15 }, (_, i) => first + i);
}

/** True once the card's expiry month has fully passed. */
export function isExpired(m: Pick<PaymentMethod, "exp_month" | "exp_year">, now = new Date()): boolean {
  const y = now.getUTCFullYear();
  const mo = now.getUTCMonth() + 1;
  return m.exp_year < y || (m.exp_year === y && m.exp_month < mo);
}

/** "12/2031" */
export function expiry(m: Pick<PaymentMethod, "exp_month" | "exp_year">): string {
  return `${String(m.exp_month).padStart(2, "0")}/${m.exp_year}`;
}

const SAVE_METHOD_TOKEN_MAX: Record<string, number> = { authorizenet: 8192 };
const DEFAULT_SAVE_METHOD_TOKEN_MAX = 255;

export function saveMethodTokenMax(gateway: string): number {
  return SAVE_METHOD_TOKEN_MAX[gateway] ?? DEFAULT_SAVE_METHOD_TOKEN_MAX;
}

/** Client-side token check mirroring the server (Stripe `pm_…`, ANet opaque data). */
export function tokenError(gateway: string, token: string): string | null {
  const v = token.trim();
  if (!v || v.length > saveMethodTokenMax(gateway)) return "error.invalid_token";
  if (gateway === "stripe" && !/^pm_[A-Za-z0-9_]+$/.test(v)) return "error.invalid_token";
  if (gateway === "authorizenet" && /[\x00-\x08\x0b\x0c\x0e-\x1f]/.test(v)) return "error.invalid_token";
  return null;
}
