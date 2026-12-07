import { useState } from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { PackageIcon, PencilSimpleIcon, PlusIcon, TrashIcon } from "@phosphor-icons/react";
import { ListPage } from "@/components/ListPage";
import { FormError } from "@/components/Field";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Checkbox } from "@/components/ui/checkbox";
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle, DialogTrigger } from "@/components/ui/dialog";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import { Textarea } from "@/components/ui/textarea";
import { api, ApiError } from "@/lib/api";
import type { Product } from "@/lib/billing/billing";
import { formatMoney } from "@/lib/billing/billing";
import { useI18n } from "@/lib/i18n";

const CYCLES = ["one_time", "monthly", "quarterly", "semiannual", "annual", "biennial", "triennial"] as const;

export interface ProductAddon {
  id: string;
  name: string;
  description: string;
  status: string;
  sort_order: number;
  qty_min: number;
  qty_max: number;
  prices: { currency: string; cycle: string; amount: string; setup_fee: string }[];
  product_ids: string[];
}

type PriceRow = { currency: string; cycle: string; amount: string; setup_fee: string };
type Draft = {
  name: string;
  description: string;
  status: string;
  qty_min: string;
  qty_max: string;
  product_ids: string[];
  prices: PriceRow[];
};

const blank = (): Draft => ({
  name: "",
  description: "",
  status: "active",
  qty_min: "0",
  qty_max: "1",
  product_ids: [],
  prices: [],
});

function fromAddon(a: ProductAddon): Draft {
  return {
    name: a.name,
    description: a.description,
    status: a.status,
    qty_min: String(a.qty_min),
    qty_max: String(a.qty_max),
    product_ids: [...a.product_ids],
    prices: a.prices.map((p) => ({ currency: p.currency, cycle: p.cycle, amount: p.amount, setup_fee: p.setup_fee })),
  };
}

function payload(d: Draft) {
  return {
    name: d.name.trim(),
    description: d.description,
    status: d.status,
    qty_min: Number(d.qty_min),
    qty_max: Number(d.qty_max),
    product_ids: d.product_ids,
    prices: d.prices
      .filter((p) => p.amount.trim() !== "")
      .map((p) => ({ currency: p.currency, cycle: p.cycle, amount: p.amount.trim(), setup_fee: p.setup_fee.trim() || "0" })),
  };
}

function AddonDialog({ products, currencies, addon }: { products: Product[]; currencies: string[]; addon?: ProductAddon }) {
  const { t, tCode, lang } = useI18n();
  const qc = useQueryClient();
  const [open, setOpen] = useState(false);
  const [d, setD] = useState<Draft>(blank);
  const [error, setError] = useState<string | null>(null);
  const min = Number(d.qty_min);
  const max = Number(d.qty_max);
  const valid =
    d.name.trim() !== "" &&
    Number.isInteger(min) &&
    Number.isInteger(max) &&
    min >= 0 &&
    max >= 1 &&
    min <= max &&
    max <= 1000 &&
    (d.status !== "active" || d.product_ids.length > 0);
  const save = useMutation({
    mutationFn: () =>
      api(addon ? `/admin/catalog/addons/${addon.id}` : "/admin/catalog/addons", {
        method: addon ? "PUT" : "POST",
        body: payload(d),
      }),
    onSuccess: () => {
      setOpen(false);
      setError(null);
      void qc.invalidateQueries({ queryKey: ["admin", "catalog", "addons"] });
    },
    onError: (e) => setError(e instanceof ApiError ? tCode(e.code) : t("error.internal")),
  });
  const toggle = (id: string, on: boolean) =>
    setD((x) => ({ ...x, product_ids: on ? [...x.product_ids, id] : x.product_ids.filter((y) => y !== id) }));
  const setPrice = (i: number, patch: Partial<PriceRow>) =>
    setD((x) => ({ ...x, prices: x.prices.map((p, j) => (j === i ? { ...p, ...patch } : p)) }));
  return (
    <Dialog
      open={open}
      onOpenChange={(o) => {
        setOpen(o);
        if (o) {
          setD(addon ? fromAddon(addon) : blank());
          setError(null);
        }
      }}
    >
      <DialogTrigger asChild>
        {addon ? (
          <Button size="icon" variant="ghost" aria-label={t("common.edit")}>
            <PencilSimpleIcon aria-hidden />
          </Button>
        ) : (
          <Button size="sm">
            <PlusIcon aria-hidden />
            {t("product_addons.new")}
          </Button>
        )}
      </DialogTrigger>
      <DialogContent className="max-h-[90dvh] overflow-y-auto sm:max-w-xl">
        <DialogHeader>
          <DialogTitle>{addon ? t("product_addons.edit") : t("product_addons.new")}</DialogTitle>
          <DialogDescription>{t("product_addons.dialog_hint")}</DialogDescription>
        </DialogHeader>
        <form
          id="product-addon-form"
          className="grid gap-4"
          onSubmit={(e) => {
            e.preventDefault();
            if (valid) save.mutate();
          }}
        >
          <FormError message={error} />
          <div className="grid gap-2">
            <Label htmlFor="pa-name">{t("product_addons.name")}</Label>
            <Input id="pa-name" required maxLength={200} value={d.name} onChange={(e) => setD({ ...d, name: e.target.value })} />
          </div>
          <div className="grid gap-2">
            <Label htmlFor="pa-desc">{t("product_addons.description")}</Label>
            <Textarea id="pa-desc" rows={2} value={d.description} onChange={(e) => setD({ ...d, description: e.target.value })} />
          </div>
          <div className="grid gap-4 sm:grid-cols-3">
            <div className="grid gap-2">
              <Label>{t("product_addons.status")}</Label>
              <Select value={d.status} onValueChange={(v) => setD({ ...d, status: v })}>
                <SelectTrigger className="w-full">
                  <SelectValue />
                </SelectTrigger>
                <SelectContent>
                  {["active", "hidden", "retired"].map((s) => (
                    <SelectItem key={s} value={s}>
                      {tCode(`status.${s}`)}
                    </SelectItem>
                  ))}
                </SelectContent>
              </Select>
            </div>
            <div className="grid gap-2">
              <Label htmlFor="pa-min">{t("product_addons.qty_min")}</Label>
              <Input id="pa-min" inputMode="numeric" value={d.qty_min} onChange={(e) => setD({ ...d, qty_min: e.target.value })} />
            </div>
            <div className="grid gap-2">
              <Label htmlFor="pa-max">{t("product_addons.qty_max")}</Label>
              <Input id="pa-max" inputMode="numeric" value={d.qty_max} onChange={(e) => setD({ ...d, qty_max: e.target.value })} />
            </div>
          </div>
          <p className="text-xs text-muted-foreground">{t("product_addons.qty_hint")}</p>
          <div className="grid gap-2">
            <Label>{t("product_addons.products")}</Label>
            <p className="text-xs text-muted-foreground">{t("product_addons.products_hint")}</p>
            <div className="grid max-h-40 gap-2 overflow-y-auto rounded-md border p-2">
              {products.map((p) => (
                <label key={p.id} className="flex items-center gap-2 text-sm">
                  <Checkbox checked={d.product_ids.includes(p.id)} onCheckedChange={(v) => toggle(p.id, v === true)} />
                  {p.name}
                </label>
              ))}
              {products.length === 0 && <span className="text-sm text-muted-foreground">{t("products.empty")}</span>}
            </div>
          </div>
          <div className="grid gap-2">
            <div className="flex items-center justify-between gap-2">
              <Label>{t("product_addons.prices")}</Label>
              <Button
                type="button"
                size="sm"
                variant="outline"
                disabled={!currencies[0]}
                onClick={() =>
                  setD({
                    ...d,
                    prices: [...d.prices, { currency: currencies[0] ?? "EUR", cycle: "monthly", amount: "", setup_fee: "0" }],
                  })
                }
              >
                <PlusIcon aria-hidden />
                {t("common.add")}
              </Button>
            </div>
            {d.prices.map((p, i) => (
              <div key={i} className="grid grid-cols-[5rem_8rem_1fr_1fr_auto] gap-2">
                <Select value={p.currency} onValueChange={(v) => setPrice(i, { currency: v })}>
                  <SelectTrigger className="w-full" aria-label={t("billing.currency")}>
                    <SelectValue />
                  </SelectTrigger>
                  <SelectContent>
                    {currencies.map((c) => (
                      <SelectItem key={c} value={c}>
                        {c}
                      </SelectItem>
                    ))}
                  </SelectContent>
                </Select>
                <Select value={p.cycle} onValueChange={(v) => setPrice(i, { cycle: v })}>
                  <SelectTrigger className="w-full" aria-label={t("billing.cycle")}>
                    <SelectValue />
                  </SelectTrigger>
                  <SelectContent>
                    {CYCLES.map((c) => (
                      <SelectItem key={c} value={c}>
                        {tCode(`cycle.${c}`)}
                      </SelectItem>
                    ))}
                  </SelectContent>
                </Select>
                <Input inputMode="decimal" placeholder={formatMoney("0", p.currency, lang)} value={p.amount} onChange={(e) => setPrice(i, { amount: e.target.value })} />
                <Input inputMode="decimal" placeholder="setup" value={p.setup_fee} onChange={(e) => setPrice(i, { setup_fee: e.target.value })} />
                <Button type="button" size="icon" variant="ghost" aria-label={t("common.delete")} onClick={() => setD({ ...d, prices: d.prices.filter((_, j) => j !== i) })}>
                  <TrashIcon aria-hidden />
                </Button>
              </div>
            ))}
          </div>
        </form>
        <DialogFooter>
          <Button type="submit" form="product-addon-form" disabled={!valid || save.isPending}>
            {t("common.save")}
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}

/** Admin list of product addons (WHMCS Product Addons parity). */
export function AdminProductAddonsPage() {
  const { t, tCode } = useI18n();
  const addons = useQuery({
    queryKey: ["admin", "catalog", "addons"],
    queryFn: () => api<{ items: ProductAddon[] }>("/admin/catalog/addons"),
  });
  const products = useQuery({
    queryKey: ["admin", "products"],
    queryFn: () => api<{ items: Product[] }>("/admin/catalog/products"),
  });
  const currencies = useQuery({
    queryKey: ["currencies"],
    queryFn: () => api<{ items: { code: string }[] }>("/currencies"),
  });
  const productName = (id: string) => products.data?.items.find((p) => p.id === id)?.name ?? id.slice(0, 8);
  const ccy = (currencies.data?.items ?? []).map((c) => c.code);
  return (
    <ListPage<ProductAddon>
      title={t("product_addons.title")}
      description={t("product_addons.subtitle")}
      actions={<AddonDialog products={products.data?.items ?? []} currencies={ccy} />}
      emptyIcon={PackageIcon}
      emptyTitle={t("product_addons.empty")}
      emptyDescription={t("product_addons.empty_help")}
      rows={addons.data?.items}
      rowKey={(a) => a.id}
      loading={addons.isLoading}
      columns={[
        {
          header: t("product_addons.name"),
          primary: true,
          cell: (a) => (
            <>
              {a.name}{" "}
              <Badge variant="outline">{tCode(`status.${a.status}`)}</Badge>
            </>
          ),
        },
        {
          header: t("product_addons.parents"),
          cell: (a) =>
            a.product_ids.length ? (
              <div className="flex flex-wrap gap-1">
                {a.product_ids.map((id) => (
                  <Badge key={id} variant="secondary">
                    {productName(id)}
                  </Badge>
                ))}
              </div>
            ) : (
              <span className="text-muted-foreground">—</span>
            ),
        },
        {
          header: t("product_addons.qty_min"),
          cell: (a) => t("product_addons.qty", { min: a.qty_min, max: a.qty_max }),
        },
        {
          header: "",
          cell: (a) => (
            <div className="flex justify-end">
              <AddonDialog products={products.data?.items ?? []} currencies={ccy} addon={a} />
            </div>
          ),
        },
      ]}
    />
  );
}
