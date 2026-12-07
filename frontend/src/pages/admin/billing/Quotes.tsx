import { useState } from "react";
import { CopyIcon, FileTextIcon, PaperPlaneTiltIcon, PencilSimpleIcon, PlusIcon, ReceiptIcon, TrashIcon, DownloadSimpleIcon } from "@phosphor-icons/react";
import { useMutation, useQueryClient } from "@tanstack/react-query";
import { toast } from "sonner";
import { ConfirmAction } from "@/components/ConfirmAction";
import { Button } from "@/components/ui/button";
import { Dialog, DialogContent, DialogFooter, DialogHeader, DialogTitle, DialogTrigger } from "@/components/ui/dialog";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { Textarea } from "@/components/ui/textarea";
import { CustomerPicker } from "@/components/admin/CustomerPicker";
import { DataTable } from "@/components/DataTable";
import { FormError } from "@/components/Field";
import { QuoteBody, QuoteStatus } from "@/pages/client/billing/Quotes";
import { api, ApiError } from "@/lib/api";
import { formatDate, formatMoney } from "@/lib/billing/billing";
import type { Quote, QuoteItem } from "@/lib/p2";
import { useI18n } from "@/lib/i18n";

const line = (): QuoteItem => ({ description: "", quantity: "1", unit_price: "0", tax_rate: "0" });

function inDays(n: number) {
  const d = new Date(Date.now() + n * 864e5);
  return d.toISOString().slice(0, 10);
}

export type QuoteDraft = {
  customer_id: string;
  currency: string;
  subject: string;
  notes: string;
  valid_until: string;
  items: QuoteItem[];
};

export const blankQuote = (): QuoteDraft => ({
  customer_id: "",
  currency: "EUR",
  subject: "",
  notes: "",
  valid_until: inDays(30),
  items: [line()],
});

/** Prefill the create/edit dialog from an existing draft quote. */
export function quoteDraftFrom(q: Quote): QuoteDraft {
  return {
    customer_id: q.customer_id,
    currency: q.currency,
    subject: q.subject,
    notes: q.notes,
    valid_until: q.valid_until.slice(0, 10),
    items: q.items.length
      ? q.items.map(({ description, quantity, unit_price, tax_rate }) => ({
          description,
          quantity: String(quantity),
          unit_price: String(unit_price),
          tax_rate: String(tax_rate),
        }))
      : [line()],
  };
}

/** Body for POST /admin/quotes and PUT /admin/quotes/{id}. */
export function quotePayload(d: QuoteDraft) {
  return {
    customer_id: d.customer_id,
    currency: d.currency,
    subject: d.subject.trim(),
    notes: d.notes,
    valid_until: d.valid_until,
    items: d.items.map(({ description, quantity, unit_price, tax_rate }) => ({
      description: description.trim(),
      quantity,
      unit_price,
      tax_rate,
    })),
  };
}

function QuoteDialog({ initial, onDone, trigger }: { initial?: Quote; onDone: () => void; trigger: React.ReactNode }) {
  const { t, tCode } = useI18n();
  const [open, setOpen] = useState(false);
  const [d, setD] = useState<QuoteDraft>(() => (initial ? quoteDraftFrom(initial) : blankQuote()));
  const [error, setError] = useState<string | null>(null);
  const save = useMutation({
    mutationFn: () =>
      api(initial ? `/admin/quotes/${initial.id}` : "/admin/quotes", {
        method: initial ? "PUT" : "POST",
        body: quotePayload(d),
      }),
    onSuccess: () => {
      setOpen(false);
      setError(null);
      if (!initial) setD(blankQuote());
      onDone();
    },
    onError: (e) => setError(e instanceof ApiError ? tCode(e.code) : t("error.internal")),
  });
  const setItem = (i: number, k: keyof QuoteItem, v: string) =>
    setD((x) => ({ ...x, items: x.items.map((it, j) => (j === i ? { ...it, [k]: v } : it)) }));
  return (
    <Dialog
      open={open}
      onOpenChange={(o) => {
        setOpen(o);
        if (o) {
          setD(initial ? quoteDraftFrom(initial) : blankQuote());
          setError(null);
        }
      }}
    >
      <DialogTrigger asChild>{trigger}</DialogTrigger>
      <DialogContent className="max-h-[90dvh] overflow-y-auto sm:max-w-2xl">
        <DialogHeader><DialogTitle>{initial ? t("quotes.edit") : t("quotes.new")}</DialogTitle></DialogHeader>
        <form className="grid gap-4" onSubmit={(e) => { e.preventDefault(); save.mutate(); }}>
          <FormError message={error} />
          <div className="grid gap-2"><Label>{t("quotes.customer")}</Label>
            <CustomerPicker value={d.customer_id} onChange={(customer_id) => setD((x) => ({ ...x, customer_id }))} /></div>
          <div className="grid gap-3 *:min-w-0 sm:grid-cols-3">
            <div className="grid gap-2 sm:col-span-2"><Label htmlFor="q-sub">{t("quotes.subject")}</Label><Input id="q-sub" required value={d.subject} onChange={(e) => setD((x) => ({ ...x, subject: e.target.value }))} /></div>
            <div className="grid gap-2"><Label htmlFor="q-cur">{t("billing.currency")}</Label><Input id="q-cur" maxLength={3} className="uppercase" value={d.currency} onChange={(e) => setD((x) => ({ ...x, currency: e.target.value.toUpperCase() }))} /></div>
          </div>
          <div className="grid gap-2"><Label htmlFor="q-valid">{t("quotes.valid_until")}</Label><Input id="q-valid" type="date" required value={d.valid_until} onChange={(e) => setD((x) => ({ ...x, valid_until: e.target.value }))} /></div>
          <div className="grid gap-3">
            <Label>{t("quotes.lines")}</Label>
            {d.items.map((it, i) => (
              <div key={i} className="grid grid-cols-2 gap-2 rounded-md border p-3 sm:grid-cols-[1fr_5rem_7rem_5rem_auto] sm:items-end">
                <div className="col-span-2 grid gap-1 sm:col-span-1"><Label className="text-xs" htmlFor={`d${i}`}>{t("billing.description")}</Label><Input id={`d${i}`} required value={it.description} onChange={(e) => setItem(i, "description", e.target.value)} /></div>
                <div className="grid gap-1"><Label className="text-xs" htmlFor={`q${i}`}>{t("billing.quantity")}</Label><Input id={`q${i}`} inputMode="decimal" value={it.quantity} onChange={(e) => setItem(i, "quantity", e.target.value)} /></div>
                <div className="grid gap-1"><Label className="text-xs" htmlFor={`p${i}`}>{t("billing.unit_price")}</Label><Input id={`p${i}`} inputMode="decimal" value={it.unit_price} onChange={(e) => setItem(i, "unit_price", e.target.value)} /></div>
                <div className="grid gap-1"><Label className="text-xs" htmlFor={`t${i}`}>{t("billing.tax")} %</Label><Input id={`t${i}`} inputMode="decimal" value={it.tax_rate} onChange={(e) => setItem(i, "tax_rate", e.target.value)} /></div>
                <Button type="button" variant="ghost" size="icon" aria-label={t("common.delete")} disabled={d.items.length === 1} onClick={() => setD((x) => ({ ...x, items: x.items.filter((_, j) => j !== i) }))}><TrashIcon aria-hidden /></Button>
              </div>
            ))}
            <Button type="button" variant="outline" size="sm" className="self-start" onClick={() => setD((x) => ({ ...x, items: [...x.items, line()] }))}><PlusIcon aria-hidden />{t("quotes.add_line")}</Button>
          </div>
          <div className="grid gap-2"><Label htmlFor="q-notes">{t("quotes.notes")}</Label><Textarea id="q-notes" value={d.notes} onChange={(e) => setD((x) => ({ ...x, notes: e.target.value }))} /></div>
          <DialogFooter><Button type="submit" disabled={save.isPending || !d.customer_id}>{t("common.save")}</Button></DialogFooter>
        </form>
      </DialogContent>
    </Dialog>
  );
}

function ViewQuote({ q }: { q: Quote }) {
  const { t } = useI18n();
  return (
    <Dialog>
      <DialogTrigger asChild><Button size="sm" variant="outline">{t("common.open")}</Button></DialogTrigger>
      <DialogContent className="max-h-[90dvh] overflow-y-auto sm:max-w-2xl">
        <DialogHeader><DialogTitle className="flex items-center gap-2">{q.number} <QuoteStatus status={q.status} /></DialogTitle></DialogHeader>
        <p className="text-sm text-muted-foreground">{q.customer_email} · {q.subject}</p>
        <div className="overflow-hidden rounded-md border"><QuoteBody q={q} /></div>
      </DialogContent>
    </Dialog>
  );
}

export function AdminQuotesPage() {
  const { t, tCode, lang } = useI18n();
  const qc = useQueryClient();
  const [error, setError] = useState<string | null>(null);
  const refresh = () => void qc.invalidateQueries({ queryKey: ["admin", "quotes"] });
  const onError = (e: unknown) => setError(e instanceof ApiError ? tCode(e.code) : t("error.internal"));
  const send = useMutation({ mutationFn: (id: string) => api(`/admin/quotes/${id}/send`, { method: "POST" }), onSuccess: refresh, onError });
  const del = useMutation({ mutationFn: (id: string) => api(`/admin/quotes/${id}`, { method: "DELETE" }), onSuccess: refresh, onError });
  const dup = useMutation({
    mutationFn: (id: string) => api<Quote>(`/admin/quotes/${id}/duplicate`, { method: "POST" }),
    onSuccess: () => { toast.success(t("quotes.duplicated")); refresh(); },
    onError,
  });
  const accept = useMutation({
    mutationFn: (id: string) => api<{ invoice_id: string }>(`/admin/quotes/${id}/accept`, { method: "POST" }),
    onSuccess: () => { toast.success(t("quotes.accepted_admin")); refresh(); },
    onError,
  });
  return (
    <div className="flex flex-col gap-3">
      <FormError message={error} />
      <DataTable<Quote>
        title={t("quotes.title")}
        path="/admin/quotes"
        queryKey={["admin", "quotes"]}
        toolbar={<QuoteDialog onDone={refresh} trigger={<Button size="sm"><PlusIcon aria-hidden />{t("quotes.new")}</Button>} />}
        emptyIcon={FileTextIcon}
        emptyTitle={t("quotes.empty")}
        columns={[
          { header: t("billing.number"), primary: true, cell: (q) => <span className="font-medium">{q.number}</span> },
          { header: t("quotes.customer"), cell: (q) => q.customer_email },
          { header: t("quotes.subject"), cell: (q) => q.subject },
          { header: t("billing.total"), cell: (q) => formatMoney(q.total, q.currency, lang) },
          { header: t("quotes.valid_until"), cell: (q) => formatDate(q.valid_until, lang) },
          { header: t("billing.status"), cell: (q) => <QuoteStatus status={q.status} /> },
          { header: "", cell: (q) => (
            <div className="flex justify-end gap-1">
              <ViewQuote q={q} />
              <Button asChild size="icon" variant="ghost"><a href={`/api/v1/admin/quotes/${q.id}/pdf`} aria-label={t("quotes.download_pdf")}><DownloadSimpleIcon aria-hidden /></a></Button>
              <Button size="icon" variant="ghost" aria-label={t("quotes.duplicate")} disabled={dup.isPending} onClick={() => dup.mutate(q.id)}><CopyIcon aria-hidden /></Button>
              {q.status === "sent" && (
                <ConfirmAction title={t("quotes.force_accept")} description={t("quotes.force_accept_confirm")} confirmLabel={t("quotes.force_accept")} onConfirm={() => accept.mutate(q.id)}>
                  <Button size="sm" variant="secondary" disabled={accept.isPending}><ReceiptIcon aria-hidden />{t("quotes.force_accept")}</Button>
                </ConfirmAction>
              )}
              {q.status === "accepted" && q.invoice_id && (
                <Button asChild size="sm" variant="outline"><a href={`/admin/invoices/${q.invoice_id}`}>{t("quotes.view_invoice")}</a></Button>
              )}
              {q.status === "draft" && <>
                <QuoteDialog
                  initial={q}
                  onDone={refresh}
                  trigger={<Button size="icon" variant="ghost" aria-label={t("common.edit")}><PencilSimpleIcon aria-hidden /></Button>}
                />
                <Button size="sm" onClick={() => send.mutate(q.id)}><PaperPlaneTiltIcon aria-hidden />{t("quotes.send")}</Button>
                <Button size="icon" variant="ghost" aria-label={t("common.delete")} onClick={() => del.mutate(q.id)}><TrashIcon aria-hidden /></Button>
              </>}
            </div>) },
        ]} />
    </div>
  );
}
import { FileTextIcon, PaperPlaneTiltIcon, PlusIcon, TrashIcon, DownloadSimpleIcon } from "@phosphor-icons/react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import type { Quote, QuoteConversionStats, QuoteItem } from "@/lib/p2";
function NewQuote({ onDone }: { onDone: () => void }) {
  const [customer, setCustomer] = useState("");
  const [currency, setCurrency] = useState("EUR");
  const [subject, setSubject] = useState("");
  const [notes, setNotes] = useState("");
  const [valid, setValid] = useState(inDays(30));
  const [items, setItems] = useState<QuoteItem[]>([line()]);
    mutationFn: () => api("/admin/quotes", { method: "POST", body: { customer_id: customer, currency, subject, notes, valid_until: valid, items } }),
    onSuccess: () => { setOpen(false); setItems([line()]); setSubject(""); setNotes(""); onDone(); },
  const setItem = (i: number, k: keyof QuoteItem, v: string) => setItems((xs) => xs.map((x, j) => (j === i ? { ...x, [k]: v } : x)));
    <Dialog open={open} onOpenChange={setOpen}>
      <DialogTrigger asChild><Button size="sm"><PlusIcon aria-hidden />{t("quotes.new")}</Button></DialogTrigger>
        <DialogHeader><DialogTitle>{t("quotes.new")}</DialogTitle></DialogHeader>
            <CustomerPicker value={customer} onChange={setCustomer} /></div>
            <div className="grid gap-2 sm:col-span-2"><Label htmlFor="q-sub">{t("quotes.subject")}</Label><Input id="q-sub" required value={subject} onChange={(e) => setSubject(e.target.value)} /></div>
            <div className="grid gap-2"><Label htmlFor="q-cur">{t("billing.currency")}</Label><Input id="q-cur" maxLength={3} className="uppercase" value={currency} onChange={(e) => setCurrency(e.target.value.toUpperCase())} /></div>
          <div className="grid gap-2"><Label htmlFor="q-valid">{t("quotes.valid_until")}</Label><Input id="q-valid" type="date" required value={valid} onChange={(e) => setValid(e.target.value)} /></div>
            {items.map((it, i) => (
                <Button type="button" variant="ghost" size="icon" aria-label={t("common.delete")} disabled={items.length === 1} onClick={() => setItems((xs) => xs.filter((_, j) => j !== i))}><TrashIcon aria-hidden /></Button>
            <Button type="button" variant="outline" size="sm" className="self-start" onClick={() => setItems((xs) => [...xs, line()])}><PlusIcon aria-hidden />{t("quotes.add_line")}</Button>
          <div className="grid gap-2"><Label htmlFor="q-notes">{t("quotes.notes")}</Label><Textarea id="q-notes" value={notes} onChange={(e) => setNotes(e.target.value)} /></div>
          <DialogFooter><Button type="submit" disabled={save.isPending || !customer}>{t("common.save")}</Button></DialogFooter>
        {q.order_id && <p className="text-sm text-muted-foreground">{t("quotes.linked_order")}: <a className="underline-offset-4 hover:underline" href={`/admin/orders/${q.order_id}`}>{q.order_id.slice(0, 8)}…</a></p>}
function ConversionSummary() {
  const s = useQuery({ queryKey: ["admin", "quotes", "conversion"], queryFn: () => api<QuoteConversionStats>("/admin/quotes/conversion") });
  const d = s.data;
  if (!d) return null;
  const cells: [string, string | number][] = [
    [t("quotes.conversion.sent"), d.sent],
    [t("quotes.conversion.accepted"), d.accepted],
    [t("quotes.conversion.declined"), d.declined],
    [t("quotes.conversion.expired"), d.expired],
    [t("quotes.conversion.with_order"), d.with_order],
    [t("quotes.conversion.rate"), `${d.conversion_rate}%`],
  ];
    <section aria-label={t("quotes.conversion.title")} className="grid gap-2 rounded-md border bg-muted/30 p-3 sm:grid-cols-3 lg:grid-cols-6">
      <p className="sm:col-span-3 lg:col-span-6 text-sm font-medium">{t("quotes.conversion.title")}</p>
      {cells.map(([label, value]) => (
        <div key={label} className="min-w-0">
          <p className="text-xs text-muted-foreground">{label}</p>
          <p className="tabular-nums text-lg font-semibold">{value}</p>
        </div>
      ))}
    </section>
  const refresh = () => {
    void qc.invalidateQueries({ queryKey: ["admin", "quotes"] });
      <ConversionSummary />
      <DataTable<Quote> title={t("quotes.title")} path="/admin/quotes" queryKey={["admin", "quotes"]} toolbar={<NewQuote onDone={refresh} />} emptyIcon={FileTextIcon} emptyTitle={t("quotes.empty")}
