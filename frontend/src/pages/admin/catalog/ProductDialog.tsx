import { useState } from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { PencilSimpleIcon, PlusIcon, TrashIcon } from "@phosphor-icons/react";
import { toast } from "sonner";
import { DraftNotice } from "@/components/DraftNotice";
import { Field, FormError } from "@/components/Field";
import { ImageUrlField } from "@/components/admin/ImageUrlField";
import { SelectField } from "@/components/SelectField";
import { Button } from "@/components/ui/button";
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle, DialogTrigger } from "@/components/ui/dialog";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { Textarea } from "@/components/ui/textarea";
import { api, ApiError } from "@/lib/api";
import type { CreateDialogProps } from "@/components/ui/create";
import { useCreateDialog } from "@/lib/admin/createDialog";
import { useDialogDraft } from "@/lib/drafts";
import { useQuickCreate } from "@/lib/admin/quickCreate";
import { slugify } from "@/lib/slug";
import type { Product } from "@/lib/billing/billing";
import { useI18n } from "@/lib/i18n";

export const PRODUCT_CYCLES = ["monthly", "quarterly", "semiannual", "annual", "biennial", "triennial", "one_time"] as const;
type PriceRow = { currency: string; cycle: string; amount: string; setup_fee: string };
type Group = { id: string; name: string };
const priceRows = (product?: Product): PriceRow[] => product?.prices.map((p) => ({ currency: p.currency, cycle: p.cycle, amount: p.amount, setup_fee: p.setup_fee })) ?? [];

/** Admin create/edit product: name, slug, group, status, description and prices. With `onClose` it starts open and has no button. */
export function ProductDialog({ product, creating, onClose }: { product?: Product; creating?: CreateDialogProps; onClose?: () => void }) {
  const { t, tCode } = useI18n();
  const qc = useQueryClient();
  const [open, setOpen] = useState(!!creating || !!onClose);
  const [name, setName] = useState(product?.name ?? creating?.name ?? "");
  const [slug, setSlug] = useState(() => product?.slug ?? slugify(creating?.name ?? ""));
  const [slugTouched, setSlugTouched] = useState(!!product);
  const [group, setGroup] = useState(product?.group_id ?? "");
  const [status, setStatus] = useState(product?.status ?? "active");
  const [desc, setDesc] = useState(product?.description ?? "");
  const [image, setImage] = useState(product?.image_url ?? "");
  const [prices, setPrices] = useState<PriceRow[]>(() => priceRows(product));
  const [error, setError] = useState<string | null>(null);
  const groups = useQuery({ queryKey: ["admin", "catalog", "groups"], queryFn: () => api<{ items: Group[] }>("/admin/catalog/groups"), enabled: open });
  const currencies = useQuery({ queryKey: ["currencies"], queryFn: () => api<{ items: { code: string }[] }>("/currencies"), enabled: open });
  const groupItems = groups.data?.items ?? [];
  const ccy = currencies.data?.items ?? [];
  const groupValue = group || groupItems[0]?.id || "";
  const createGroup = useQuickCreate("productGroup");
  const createCurrency = useCreateDialog("currency");
  const draft = useDialogDraft(`product:${product?.id ?? "new"}`, open, { name, slug, slugTouched, group, status, desc, image, prices }, (v) => {
    setName(v.name); setSlug(v.slug); setSlugTouched(v.slugTouched); setGroup(v.group); setStatus(v.status); setDesc(v.desc); setImage(v.image); setPrices(v.prices);
  });

  const reset = () => {
    setName(product?.name ?? ""); setSlug(product?.slug ?? ""); setSlugTouched(!!product);
    setGroup(product?.group_id ?? ""); setStatus(product?.status ?? "active"); setDesc(product?.description ?? ""); setImage(product?.image_url ?? "");
    setPrices(priceRows(product));
    setError(null);
  };
  const save = useMutation({
    mutationFn: async () => {
      const body = { group_id: groupValue, name: name.trim(), slug, status, description: desc, image_url: image.trim() };
      const p = product
        ? await api<Product>(`/admin/catalog/products/${product.id}`, { method: "PATCH", body })
        : await api<Product>("/admin/catalog/products", { method: "POST", body });
      await api(`/admin/catalog/products/${p.id}/prices`, { method: "PUT", body: { prices: prices.filter((r) => r.amount.trim() !== "").map((r) => ({ ...r, setup_fee: r.setup_fee.trim() || "0" })) } });
      return p;
    },
    onSuccess: (p) => {
      toast.success(t(product ? "common.saved" : "products.created"));
      draft.clear();
      if (creating) return creating.onCreated(p.id, p);
      void qc.invalidateQueries({ queryKey: ["admin", "products"] });
      setOpen(false);
      onClose?.();
    },
    onError: (e) => setError(e instanceof ApiError ? tCode(e.code) : t("error.internal")),
  });
  const setRow = (i: number, k: keyof PriceRow, v: string) => setPrices((rows) => rows.map((r, j) => (j === i ? { ...r, [k]: v } : r)));
  const canSave = name.trim() && slug && groupValue && !save.isPending;
  return (
    <Dialog open={open} onOpenChange={(o) => { if (creating) return creating.onClose(); if (onClose) return onClose(); setOpen(o); if (o) reset(); }}>
      {!creating && !onClose && <DialogTrigger asChild>
        {product
          ? <Button variant="outline" size="sm"><PencilSimpleIcon aria-hidden />{t("common.edit")}</Button>
          : <Button><PlusIcon aria-hidden />{t("products.add")}</Button>}
      </DialogTrigger>}
      <DialogContent className="max-h-[90dvh] overflow-y-auto sm:max-w-2xl">
        <form className="grid gap-4" onSubmit={(e) => { e.preventDefault(); save.mutate(); }}>
          <DialogHeader>
            <DialogTitle>{product ? `${t("common.edit")}: ${product.name}` : t("products.add")}</DialogTitle>
            <DialogDescription>{t("products.add_help")}</DialogDescription>
          </DialogHeader>
          <div className="grid gap-4 sm:grid-cols-2">
            <Field id="pd-name" required label={t("products.name")} value={name} onChange={(e) => { setName(e.target.value); if (!slugTouched) setSlug(slugify(e.target.value)); }} />
            <Field id="pd-slug" required label={t("products.slug")} hint={t("products.slug_hint")} value={slug} onChange={(e) => { setSlugTouched(true); setSlug(slugify(e.target.value)); }} />
            <SelectField id="pd-group" label={t("products.group")} value={groupValue} onChange={setGroup} options={groupItems.map((g) => ({ value: g.id, label: g.name }))} placeholder={t("products.choose_group")} create={createGroup} />
            <SelectField id="pd-status" label={t("billing.status")} value={status} onChange={setStatus} options={["active", "hidden", "retired"].map((s) => ({ value: s, label: tCode(`status.${s}`) }))} />
            <div className="grid gap-2 sm:col-span-2"><Label htmlFor="pd-desc">{t("products.description")}</Label><Textarea id="pd-desc" rows={3} value={desc} onChange={(e) => setDesc(e.target.value)} /></div>
            <ImageUrlField id="pd-image" className="sm:col-span-2" label={t("products.image")} value={image} onChange={setImage} preferPath hint={t("products.image_hint")} />
          </div>
          <div className="grid gap-2">
            <div className="flex items-center justify-between gap-2">
              <Label>{t("billing.prices")}</Label>
              <Button type="button" variant="outline" size="sm" disabled={ccy.length === 0} onClick={() => setPrices((r) => [...r, { currency: ccy[0]?.code ?? "", cycle: "monthly", amount: "", setup_fee: "" }])}><PlusIcon aria-hidden />{t("products.add_price")}</Button>
            </div>
            {prices.length === 0 && <p className="text-sm text-muted-foreground">{t("products.no_prices")}</p>}
            {prices.map((r, i) => (
              <div key={i} className="grid grid-cols-2 items-end gap-2 sm:grid-cols-[1fr_1fr_1fr_1fr_auto]">
                <SelectField id={`pd-c${i}`} label={t("billing.currency")} value={r.currency} onChange={(v) => setRow(i, "currency", v)} options={ccy.map((c) => ({ value: c.code, label: c.code }))} create={createCurrency} />
                <SelectField id={`pd-y${i}`} label={t("products.cycle")} value={r.cycle} onChange={(v) => setRow(i, "cycle", v)} options={PRODUCT_CYCLES.map((c) => ({ value: c, label: tCode(`cycle.${c}`) }))} />
                <div className="grid gap-2"><Label htmlFor={`pd-a${i}`}>{t("products.amount")}</Label><Input id={`pd-a${i}`} inputMode="decimal" value={r.amount} onChange={(e) => setRow(i, "amount", e.target.value)} /></div>
                <div className="grid gap-2"><Label htmlFor={`pd-s${i}`}>{t("products.setup_fee")}</Label><Input id={`pd-s${i}`} inputMode="decimal" value={r.setup_fee} onChange={(e) => setRow(i, "setup_fee", e.target.value)} /></div>
                <Button type="button" variant="ghost" size="icon" aria-label={t("common.delete")} onClick={() => setPrices((rows) => rows.filter((_, j) => j !== i))}><TrashIcon aria-hidden /></Button>
              </div>
            ))}
          </div>
          <FormError message={error} />
          <DialogFooter><DraftNotice draft={draft} /><Button type="submit" disabled={!canSave}>{product ? t("common.save") : t("products.create")}</Button></DialogFooter>
        </form>
      </DialogContent>
    </Dialog>
  );
}
