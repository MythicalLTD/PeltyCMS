import { formatDate, type Invoice } from "@/lib/billing/billing";
import { useI18n } from "@/lib/i18n";

/** Unpaid and past its due date (the server keeps such invoices "unpaid"). */
export function isOverdue(i: Pick<Invoice, "status" | "due_at">, now = Date.now()): boolean {
  return i.status === "unpaid" && !!i.due_at && new Date(i.due_at).getTime() < now;
}

/** An invoice's due date, marked when it has passed without payment. */
export function DueDate({ invoice }: { invoice: Pick<Invoice, "status" | "due_at"> }) {
  const { t, lang } = useI18n();
  const date = formatDate(invoice.due_at, lang);
  return isOverdue(invoice) ? <span className="text-destructive">{date} · {t("home.overdue")}</span> : <>{date}</>;
}
