export type PipeProtocol = "none" | "imap" | "pop3";
export const PIPE_PROTOCOLS: PipeProtocol[] = ["none", "imap", "pop3"];
export interface DeptSettings {
  id: string; name: string; email: string; auto_reply: boolean; auto_reply_text: string;
  pipe_protocol: PipeProtocol; pipe_host: string; pipe_port: number; pipe_tls: boolean; pipe_username: string;
  pipe_unknown_sender: "reject" | "guest";
  has_password: boolean; has_inbound_token: boolean; pipe_last_run: string | null; pipe_last_error: string;
}
export type SpamKind = "sender" | "domain" | "subject" | "phrase";
export const SPAM_KINDS: SpamKind[] = ["sender", "domain", "subject", "phrase"];
export interface SpamRule { id: string; kind: SpamKind; value: string; hits: number }
export interface TimeEntry {
  id: string;
  staff_name: string | null;
  minutes: number;
  note: string;
  billable: boolean;
  hourly_rate: string;
  invoice_id: string | null;
  created_at: string;
}
export interface ContactMessage { id: string; name: string; email: string; subject: string; body: string; ip: string | null; status: "new" | "read" | "spam" | "converted"; ticket_id: string | null; created_at: string }
export interface TicketTimeSummary {
  entries: TimeEntry[];
  total_minutes: number;
  billable_minutes: number;
  unbilled_minutes: number;
}

/** Default port for a protocol given TLS. */
export function defaultPort(p: PipeProtocol, tls: boolean): number {
  if (p === "pop3") return tls ? 995 : 110;
  return tls ? 993 : 143;
}

/** Public signed inbound path for a department (no origin; host comes from the site). */
export function inboundWebhookPath(departmentId: string): string {
  return `/api/v1/public/support/inbound/${departmentId}`;
}

/** Local MTA alias example that pipes one RFC 5322 message on stdin. */
export function inboundPipeCommand(departmentId: string): string {
  return `pelty-server mail pipe --department ${departmentId}`;
}

/** 95 -> "1h 35m", 30 -> "30m". */
export function formatMinutes(m: number): string {
  const h = Math.floor(m / 60);
  const r = m % 60;
  return h ? (r ? `${h}h ${r}m` : `${h}h`) : `${r}m`;
}

/** Unbilled billable minutes on a ticket time list. */
export function unbilledTicketMinutes(entries: TimeEntry[]): number {
  return entries.filter((e) => e.billable && !e.invoice_id).reduce((a, e) => a + e.minutes, 0);
}

/** Entry hourly rate when set (> 0). */
export function entryRate(rate: string | null | undefined): number {
  const n = Number(rate ?? 0);
  return Number.isFinite(n) && n > 0 ? n : 0;
}

/** Estimated unbilled amount from entry rates and an invoice fallback rate. */
export function unbilledTicketAmount(entries: TimeEntry[], invoiceFallbackRate = ""): number {
  const fallback = Number(invoiceFallbackRate);
  const fb = Number.isFinite(fallback) && fallback > 0 ? fallback : 0;
  return entries
    .filter((e) => e.billable && !e.invoice_id)
    .reduce((a, e) => {
      const r = entryRate(e.hourly_rate) || fb;
      return a + (r * e.minutes) / 60;
    }, 0);
}

/** Format a money amount to two decimals. */
export function formatAmount(n: number): string {
  return Number.isFinite(n) && n > 0 ? n.toFixed(2) : "0.00";
}

export function validEmail(e: string): boolean {
  const v = e.trim();
  const at = v.indexOf("@");
  return v.length <= 254 && at > 0 && !v.includes(" ") && v.slice(at + 1).includes(".") && !v.slice(at + 1).startsWith(".");
}
  has_password: boolean; pipe_last_run: string | null; pipe_last_error: string;
export interface TimeEntry { id: string; staff_name: string | null; minutes: number; note: string; billable: boolean; created_at: string }
export interface ContactFormMetrics {
  honeypot_discards: number;
  rate_limited: number;
  new: number;
  spam: number;
  read: number;
