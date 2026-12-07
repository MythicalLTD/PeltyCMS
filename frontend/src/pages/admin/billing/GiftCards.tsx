import { useState } from "react";
import { toast } from "sonner";
import { GiftIcon, PlusIcon, ProhibitIcon } from "@phosphor-icons/react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { ConfirmAction } from "@/components/ConfirmAction";
import { EmptyState } from "@/components/EmptyState";
import { Field, FormError } from "@/components/Field";
import { ListCard } from "@/components/ListPage";
import { LoadError } from "@/components/LoadError";
import { PageHeader } from "@/components/PageHeader";
import { SelectField } from "@/components/SelectField";
import { StatusBadge } from "@/components/StatusBadge";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "@/components/ui/card";
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle, DialogTrigger } from "@/components/ui/dialog";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { Skeleton } from "@/components/ui/skeleton";
import { Tabs, TabsContent, TabsList, TabsTrigger } from "@/components/ui/tabs";
import { api, ApiError } from "@/lib/api";
import { formatDate, formatMoney } from "@/lib/billing/billing";
import {
  GiftBalanceResult,
  giftBalanceError,
  normalizeGiftCode,
  type GiftBalance,
} from "@/lib/billing/giftBalance";
import { useI18n } from "@/lib/i18n";

export interface GiftCard {
  id: string;
  code_last4: string;
  currency: string;
  amount: string;
  balance: string;
  status: string;
  note: string;
  expires_at: string | null;
  redeemed_at: string | null;
  created_at: string;
}

export interface GiftCardProductRow {
  product_id: string;
  name: string;
  currency: string;
  face_value: string;
  expiry_days: number | null;
  issued: number;
}

export interface GiftCardProductSettings {
  product_id: string;
  currency: string;
  face_value: string;
  expiry_days: number | null;
}

/** Validate the create form; null = invalid. */
export function giftPayload(d: { count: string; currency: string; amount: string; note: string; expires: string }) {
  const count = Number(d.count);
  const currency = d.currency.trim().toUpperCase();
  if (!Number.isInteger(count) || count < 1 || count > 100) return null;
  if (!/^[A-Z]{3}$/.test(currency) || !/^\d+(\.\d{1,4})?$/.test(d.amount.trim()) || Number(d.amount) <= 0) return null;
  return { count, currency, amount: d.amount.trim(), note: d.note.trim(), expires_at: d.expires ? new Date(`${d.expires}T23:59:59Z`).toISOString() : null };
}

/** Re-export for existing imports/tests. */
export const normalizeCode = normalizeGiftCode;

const errOf = (e: unknown, t: (k: "error.internal") => string, tCode: (k: string) => string) => (e ? (e instanceof ApiError ? tCode(e.code) : t("error.internal")) : null);

function CreateDialog() {
  const { t, tCode } = useI18n();
  const qc = useQueryClient();
  const [open, setOpen] = useState(false);
  const blank = { count: "1", currency: "EUR", amount: "", note: "", expires: "" };
  const [d, setD] = useState(blank);
  const [codes, setCodes] = useState<string[]>([]);
  const body = giftPayload(d);
  const m = useMutation({
    mutationFn: () => api<{ items: { code: string }[] }>("/admin/gift-cards", { method: "POST", body }),
    onSuccess: (r) => { setCodes(r.items.map((i) => i.code)); void qc.invalidateQueries({ queryKey: ["admin", "gift-cards"] }); },
  });
  return (
    <Dialog open={open} onOpenChange={(o) => { setOpen(o); if (o) { setD(blank); setCodes([]); m.reset(); } }}>
      <DialogTrigger asChild><Button><PlusIcon aria-hidden />{t("gift.create")}</Button></DialogTrigger>
      <DialogContent className="max-h-[90vh] overflow-y-auto">
        <DialogHeader><DialogTitle>{t("gift.create")}</DialogTitle><DialogDescription>{t("gift.create_hint")}</DialogDescription></DialogHeader>
        {codes.length ? (
          <Alert><GiftIcon aria-hidden /><AlertDescription><p className="mb-2">{t("gift.codes_once")}</p><pre className="whitespace-pre-wrap font-mono text-sm" data-testid="gift-codes">{codes.join("\n")}</pre></AlertDescription></Alert>
        ) : (
          <div className="grid gap-3 *:min-w-0 sm:grid-cols-2">
            <div className="grid gap-1.5"><Label htmlFor="gc-amount">{t("billing.amount")}</Label><Input id="gc-amount" inputMode="decimal" value={d.amount} onChange={(e) => setD({ ...d, amount: e.target.value })} /></div>
            <div className="grid gap-1.5"><Label htmlFor="gc-cur">{t("currency.code")}</Label><Input id="gc-cur" maxLength={3} value={d.currency} onChange={(e) => setD({ ...d, currency: e.target.value })} /></div>
            <div className="grid gap-1.5"><Label htmlFor="gc-count">{t("gift.count")}</Label><Input id="gc-count" inputMode="numeric" value={d.count} onChange={(e) => setD({ ...d, count: e.target.value })} /></div>
            <div className="grid gap-1.5"><Label htmlFor="gc-exp">{t("gift.expires")}</Label><Input id="gc-exp" type="date" value={d.expires} onChange={(e) => setD({ ...d, expires: e.target.value })} /></div>
            <div className="grid gap-1.5 sm:col-span-2"><Label htmlFor="gc-note">{t("gift.note")}</Label><Input id="gc-note" maxLength={500} value={d.note} onChange={(e) => setD({ ...d, note: e.target.value })} /></div>
          </div>
        )}
        <FormError message={errOf(m.error, t, tCode)} />
        <DialogFooter>{codes.length ? <Button onClick={() => setOpen(false)}>{t("common.close")}</Button> : <Button disabled={!body || m.isPending} onClick={() => m.mutate()}>{t("gift.create")}</Button>}</DialogFooter>
      </DialogContent>
    </Dialog>
  );
}

function IssuedTab() {
  const { t, tCode, lang } = useI18n();
  const qc = useQueryClient();
  const { data, isLoading } = useQuery({ queryKey: ["admin", "gift-cards"], queryFn: () => api<{ items: GiftCard[] }>("/admin/gift-cards") });
  const dis = useMutation({ mutationFn: (id: string) => api(`/admin/gift-cards/${id}/disable`, { method: "POST" }), onSuccess: () => { void qc.invalidateQueries({ queryKey: ["admin", "gift-cards"] }); } });
  return (
    <div className="flex flex-col gap-4">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <p className="text-sm text-muted-foreground">{t("gift.subtitle")}</p>
        <CreateDialog />
      </div>
      <ListCard<GiftCard>
        rows={data?.items} rowKey={(g) => g.id} loading={isLoading}
        emptyTitle={t("gift.issued_empty")}
        columns={[
          { header: t("gift.code"), primary: true, cell: (g) => <span className="font-mono">••••-{g.code_last4}</span> },
          { header: t("billing.amount"), cell: (g) => formatMoney(g.amount, g.currency, lang) },
          { header: t("gift.balance"), cell: (g) => formatMoney(g.balance, g.currency, lang) },
          { header: t("billing.status"), cell: (g) => <StatusBadge status={g.status} /> },
          { header: t("gift.expires"), cell: (g) => formatDate(g.expires_at, lang) },
          { header: t("gift.note"), cell: (g) => <span className="break-words text-muted-foreground">{g.note || "-"}</span> },
          { header: "", cell: (g) => g.status === "active" ? <Button size="sm" variant="outline" disabled={dis.isPending} onClick={() => dis.mutate(g.id)}><ProhibitIcon aria-hidden />{t("gift.disable")}</Button> : null },
        ]}
      />
      <FormError message={errOf(dis.error, t, tCode)} />
    </div>
  );
}

function StoreProductsTab() {
  const { t, tCode, lang } = useI18n();
  const list = useQuery({ queryKey: ["admin", "gift-card-products"], queryFn: () => api<{ items: GiftCardProductRow[] }>("/admin/gift-card-products") });
  const catalog = useQuery({ queryKey: ["admin", "catalog", "products"], queryFn: () => api<{ items: { id: string; name: string }[] }>("/admin/catalog/products") });
  const [open, setOpen] = useState<string | null>(null);
  const [pick, setPick] = useState("");
  const candidates = (catalog.data?.items ?? []).filter((p) => !list.data?.items.some((d) => d.product_id === p.id));
  return (
    <div className="flex flex-col gap-4">
      <p className="text-sm text-muted-foreground">{t("gift.store_hint")}</p>
      <div className="flex flex-wrap items-end gap-2">
        <div className="w-72"><SelectField id="gcp-pick" label={t("gift.make_product")} value={pick} onChange={setPick} options={candidates.map((p) => ({ value: p.id, label: p.name }))} /></div>
        <Button disabled={!pick} onClick={() => setOpen(pick)}><PlusIcon aria-hidden />{t("gift.configure")}</Button>
      </div>
      {list.isError && !list.data ? <LoadError retry={() => void list.refetch()} /> : !list.data ? <Skeleton className="h-32 w-full" /> : list.data.items.length === 0 ? <EmptyState title={t("gift.store_empty")} /> : (
        <div className="grid gap-3 md:grid-cols-2">
          {list.data.items.map((p) => (
            <Card key={p.product_id}>
              <CardHeader>
                <CardTitle className="text-base">{p.name}</CardTitle>
                <CardDescription>
                  {formatMoney(p.face_value, p.currency, lang)}
                  {p.expiry_days ? ` · ${t("gift.expiry_days_n", { n: p.expiry_days })}` : ` · ${t("gift.no_expiry")}`}
                  {` · ${t("gift.issued_n", { n: p.issued })}`}
                </CardDescription>
              </CardHeader>
              <CardContent><Button size="sm" variant="outline" onClick={() => setOpen(p.product_id)}>{t("gift.manage")}</Button></CardContent>
            </Card>
          ))}
        </div>
      )}
      {open && <ProductDialog id={open} name={catalog.data?.items.find((p) => p.id === open)?.name ?? list.data?.items.find((p) => p.product_id === open)?.name ?? ""} onClose={() => { setOpen(null); setPick(""); }} />}
      {list.isError && list.data ? <FormError message={errOf(list.error, t, tCode)} /> : null}
    </div>
  );
}

function ProductDialog({ id, name, onClose }: { id: string; name: string; onClose: () => void }) {
  const { t, tCode } = useI18n();
  const qc = useQueryClient();
  const cur = useQuery({ queryKey: ["admin", "gift-card-product", id], queryFn: () => api<{ enabled: boolean; settings: GiftCardProductSettings }>(`/admin/gift-card-products/${id}`) });
  const [draft, setDraft] = useState<GiftCardProductSettings | null>(null);
  const f = draft ?? cur.data?.settings ?? { product_id: id, currency: "EUR", face_value: "", expiry_days: null };
  const set = (p: Partial<GiftCardProductSettings>) => setDraft({ ...f, ...p });
  const refresh = () => void qc.invalidateQueries({ queryKey: ["admin", "gift-card"] });
  const save = useMutation({
    mutationFn: () => api(`/admin/gift-card-products/${id}`, {
      method: "PUT",
      body: {
        currency: f.currency.trim().toUpperCase(),
        face_value: f.face_value.trim(),
        expiry_days: f.expiry_days,
      },
    }),
    onSuccess: () => { setDraft(null); refresh(); toast.success(t("gift.saved")); },
    onError: (e) => toast.error(e instanceof ApiError ? tCode(e.code) : t("error.internal")),
  });
  const remove = useMutation({
    mutationFn: () => api(`/admin/gift-card-products/${id}`, { method: "DELETE" }),
    onSuccess: () => { refresh(); onClose(); },
    onError: (e) => toast.error(e instanceof ApiError ? tCode(e.code) : t("error.internal")),
  });
  const valid = /^[A-Za-z]{3}$/.test(f.currency.trim()) && /^\d+(\.\d{1,4})?$/.test(f.face_value.trim()) && Number(f.face_value) > 0;
  return (
    <Dialog open onOpenChange={(o) => !o && onClose()}>
      <DialogContent className="sm:max-w-md">
        <DialogHeader><DialogTitle>{name || t("gift.store_title")}</DialogTitle><DialogDescription>{t("gift.store_hint")}</DialogDescription></DialogHeader>
        {cur.isError && !cur.data ? <LoadError retry={() => void cur.refetch()} /> : !cur.data ? <Skeleton className="h-32 w-full" /> : (
          <div className="grid gap-3">
            <Field id="gcp-amount" label={t("gift.face_value")} inputMode="decimal" value={f.face_value} onChange={(e) => set({ face_value: e.target.value })} />
            <Field id="gcp-cur" label={t("currency.code")} maxLength={3} value={f.currency} onChange={(e) => set({ currency: e.target.value })} />
            <Field
              id="gcp-exp"
              label={t("gift.expiry_days")}
              hint={t("gift.expiry_days_hint")}
              inputMode="numeric"
              value={f.expiry_days ?? ""}
              onChange={(e) => {
                const v = e.target.value.trim();
                set({ expiry_days: v === "" ? null : Number(v) || null });
              }}
            />
          </div>
        )}
        <DialogFooter className="flex-wrap gap-2">
          {cur.data?.enabled && (
            <ConfirmAction title={t("gift.remove_product")} description={t("gift.remove_product_hint")} onConfirm={() => remove.mutate()} disabled={remove.isPending}>
              <Button variant="outline">{t("gift.remove_product")}</Button>
            </ConfirmAction>
          )}
          <Button disabled={!valid || save.isPending} onClick={() => save.mutate()}>{t("gift.save")}</Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}

export function AdminGiftCardsPage() {
  const { t } = useI18n();
  return (
    <Tabs defaultValue="issued" className="flex flex-col gap-6">
      <div className="flex flex-col gap-4">
        <PageHeader title={t("nav.gift_cards")} description={t("gift.page_desc")} />
        <TabsList>
          <TabsTrigger value="issued">{t("gift.issued")}</TabsTrigger>
          <TabsTrigger value="store">{t("gift.store_products")}</TabsTrigger>
        </TabsList>
      </div>
      <TabsContent value="issued" className="mt-0"><IssuedTab /></TabsContent>
      <TabsContent value="store" className="mt-0"><StoreProductsTab /></TabsContent>
    </Tabs>
  );
}

/** Client: redeem a gift card code into account credit. */
export function RedeemGiftCardDialog() {
  const { t, tCode, lang } = useI18n();
  const qc = useQueryClient();
  const [open, setOpen] = useState(false);
  const [code, setCode] = useState("");
  const check = useMutation({
    mutationFn: () => api<GiftBalance>("/public/gift-cards/balance", { method: "POST", body: { code } }),
  });
  const m = useMutation({
    mutationFn: () => api<{ currency: string; amount: string }>("/client/gift-cards/redeem", { method: "POST", body: { code } }),
    onSuccess: (r) => { setOpen(false); toast.success(t("gift.redeemed", { amount: formatMoney(r.amount, r.currency, lang) })); void qc.invalidateQueries({ queryKey: ["client"] }); },
  });
  const preview = check.data;
  const canRedeem = code.length === 19 && (!preview || preview.status === "active");
  const resetAll = () => { setCode(""); m.reset(); check.reset(); };
  return (
    <Dialog open={open} onOpenChange={(o) => { setOpen(o); if (o) resetAll(); }}>
      <DialogTrigger asChild><Button size="sm" variant="outline"><GiftIcon aria-hidden />{t("gift.redeem")}</Button></DialogTrigger>
      <DialogContent>
        <DialogHeader>
          <DialogTitle>{t("gift.redeem")}</DialogTitle>
          <DialogDescription>{t("gift.redeem_hint")}</DialogDescription>
        </DialogHeader>
        <form
          id="gift-redeem"
          onSubmit={(e) => { e.preventDefault(); if (canRedeem) m.mutate(); }}
          className="grid gap-3"
        >
          <div className="grid gap-1.5">
            <Label htmlFor="gift-redeem-code">{t("gift.code")}</Label>
            <Input
              id="gift-redeem-code"
              autoComplete="off"
              className="font-mono"
              maxLength={19}
              placeholder="XXXX-XXXX-XXXX-XXXX"
              value={code}
              onChange={(e) => {
                setCode(normalizeGiftCode(e.target.value));
                if (check.data || check.error) check.reset();
                if (m.error) m.reset();
              }}
            />
          </div>
          <p className="text-xs text-muted-foreground">{t("gift.preview_hint")}</p>
          {preview && <GiftBalanceResult b={preview} />}
          {preview && preview.status !== "active" && (
            <p className="text-sm text-destructive" data-testid="gift-not-redeemable">{t("gift.not_redeemable")}</p>
          )}
        </form>
        <FormError message={giftBalanceError(check.error, t, tCode) ?? errOf(m.error, t, tCode)} />
        <DialogFooter className="flex-col gap-2 sm:flex-row sm:justify-between">
          <Button
            type="button"
            variant="outline"
            data-testid="gift-check-before-redeem"
            disabled={code.length !== 19 || check.isPending}
            onClick={() => check.mutate()}
          >
            {t("gift.check")}
          </Button>
          <Button type="submit" form="gift-redeem" disabled={!canRedeem || m.isPending}>{t("gift.redeem")}</Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
