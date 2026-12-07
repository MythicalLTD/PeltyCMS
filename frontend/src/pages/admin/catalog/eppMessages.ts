/** Build the admin EPP message list path (unit-tested). */
export function eppMessagesPath(
  registrar: string,
  status: "all" | "pending" | "acked",
  limit = 50,
): string {
  const q = new URLSearchParams({ registrar, limit: String(limit) });
  if (status !== "all") q.set("status", status);
  return `/admin/domains/epp-messages?${q}`;
}
