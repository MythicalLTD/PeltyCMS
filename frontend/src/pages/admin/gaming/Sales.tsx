import { useMemo, useState } from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { CopyIcon, PencilSimpleIcon, PlusIcon, TrashIcon } from "@phosphor-icons/react";
import { toast } from "sonner";
import { Countdown } from "@/components/store/Countdown";
import { EmptyState } from "@/components/EmptyState";
import { Field } from "@/components/Field";
import { LoadError } from "@/components/LoadError";
import { PageHeader } from "@/components/PageHeader";
import { AlertDialog, AlertDialogAction, AlertDialogCancel, AlertDialogContent, AlertDialogDescription, AlertDialogFooter, AlertDialogHeader, AlertDialogTitle } from "@/components/ui/alert-dialog";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Checkbox } from "@/components/ui/checkbox";
import { Dialog, DialogContent, DialogFooter, DialogHeader, DialogTitle } from "@/components/ui/dialog";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { Skeleton } from "@/components/ui/skeleton";
import { Switch } from "@/components/ui/switch";
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from "@/components/ui/table";
import { api, ApiError } from "@/lib/api";
import { formatDateTime } from "@/lib/format";
import { useI18n } from "@/lib/i18n";
import {
  blankSaleForm,
  duplicateSaleForm,
  fromLocalInput,
  saleFormValid,
  saleStatus,
  toLocalInput,
  type Sale,
  type SaleForm,
  type SaleStatus,
} from "@/lib/sales";
import { cn } from "@/lib/utils";
import { useCatalog } from "@/pages/store/Store";

const toggle = (list: string[], id: string, on: boolean) => (on ? [...list, id] : list.filter((x) => x !== id));

const FILTERS: SaleStatus[] = ["running", "scheduled", "ended", "off"];

function statusVariant(st: SaleStatus): "default" | "secondary" | "outline" | "destructive" {
  if (st === "running") return "default";
  if (st === "scheduled") return "secondary";
  if (st === "ended") return "outline";
  return "outline";
}

/** Timed sales: percent off products or groups between two timestamps, no code needed. */
export function AdminSalesPage() {
  const { t, tCode, lang } = useI18n();
  const qc = useQueryClient();
  const q = useQuery({ queryKey: ["admin", "sales"], queryFn: () => api<{ items: Sale[] }>("/admin/sales") });
  const catalog = useCatalog();
  const [filter, setFilter] = useState<"all" | SaleStatus>("all");
  const [productQ, setProductQ] = useState("");
  const [edit, setEdit] = useState<{ id: string | null; f: SaleForm } | null>(null);
  const [del, setDel] = useState<Sale | null>(null);
  const fail = (e: unknown) => toast.error(e instanceof ApiError ? tCode(e.code) : t("error.internal"));
  const refresh = () => { void qc.invalidateQueries({ queryKey: ["admin", "sales"] }); void qc.invalidateQueries({ queryKey: ["public", "sales"] }); };
  const save = useMutation({
    mutationFn: ({ id, f }: { id: string | null; f: SaleForm }) => api<Sale>(id ? `/admin/sales/${id}` : "/admin/sales", {
      method: id ? "PUT" : "POST",
      body: { name: f.name.trim(), percent: f.percent, product_ids: f.product_ids, group_ids: f.group_ids, starts_at: fromLocalInput(f.starts), ends_at: fromLocalInput(f.ends), enabled: f.enabled },
    }),
    onSuccess: () => { setEdit(null); refresh(); toast.success(t("market.saved")); },
    onError: fail,
  });
  const remove = useMutation({ mutationFn: (id: string) => api(`/admin/sales/${id}`, { method: "DELETE" }), onSuccess: refresh, onError: fail });
  const set = (p: Partial<SaleForm>) => setEdit((e) => (e ? { ...e, f: { ...e.f, ...p } } : e));
  const groups = catalog.data?.groups ?? [];
  const products = catalog.data?.products;
  const filteredProducts = useMemo(() => {
    const list = products ?? [];
    const needle = productQ.trim().toLowerCase();
    if (!needle) return list;
    return list.filter((p) => p.name.toLowerCase().includes(needle));
  }, [products, productQ]);
  const label: Record<SaleStatus, string> = {
    running: t("sales.filter_running"),
    scheduled: t("sales.filter_scheduled"),
    ended: t("sales.filter_ended"),
    off: t("sales.filter_off"),
  };
  const items = useMemo(() => {
    const list = q.data?.items ?? [];
    if (filter === "all") return list;
    return list.filter((s) => saleStatus(s) === filter);
  }, [q.data?.items, filter]);
  const counts = useMemo(() => {
    const c: Record<"all" | SaleStatus, number> = { all: 0, running: 0, scheduled: 0, ended: 0, off: 0 };
    for (const s of q.data?.items ?? []) {
      c.all += 1;
      c[saleStatus(s)] += 1;
    }
    return c;
  }, [q.data?.items]);

  return (
    <div className="flex flex-col gap-6">
      <PageHeader title={t("sales.title")} description={t("sales.desc")}
        actions={<Button onClick={() => { setProductQ(""); setEdit({ id: null, f: blankSaleForm() }); }}><PlusIcon aria-hidden />{t("sales.add")}</Button>} />
      {q.isError && !q.data ? <LoadError retry={() => void q.refetch()} /> : !q.data ? <Skeleton className="h-40 w-full" /> : (
        <>
          <div className="flex flex-wrap gap-2" role="tablist" aria-label={t("sales.title")}>
            {(["all", ...FILTERS] as const).map((key) => (
              <Button key={key} type="button" size="sm" variant={filter === key ? "default" : "outline"}
                role="tab" aria-selected={filter === key} onClick={() => setFilter(key)}
                className={cn(counts[key] === 0 && key !== "all" && "opacity-60")}>
                {key === "all" ? t("sales.filter_all") : label[key]}
                <Badge variant="secondary" className="ml-1.5 tabular-nums">{counts[key]}</Badge>
              </Button>
            ))}
          </div>
          {q.data.items.length === 0 ? (
            <EmptyState title={t("sales.empty")} description={t("sales.empty_cta")}
              action={<Button onClick={() => { setProductQ(""); setEdit({ id: null, f: blankSaleForm() }); }}><PlusIcon aria-hidden />{t("sales.add")}</Button>} />
          ) : items.length === 0 ? (
            <EmptyState title={t("sales.empty_filter")} />
          ) : (
            <Table>
              <TableHeader>
                <TableRow>
                  <TableHead>{t("sales.name")}</TableHead>
                  <TableHead>{t("sales.percent")}</TableHead>
                  <TableHead>{t("sales.window")}</TableHead>
                  <TableHead>{t("market.status")}</TableHead>
                  <TableHead />
                </TableRow>
              </TableHeader>
              <TableBody>
                {items.map((s) => {
                  const st = saleStatus(s);
                  return (
                    <TableRow key={s.id} data-testid={`sale-row-${st}`}>
                      <TableCell className="font-medium">
                        {s.name}
                        <div className="text-xs text-muted-foreground">{t("sales.targets", { p: s.product_ids.length, g: s.group_ids.length })}</div>
                      </TableCell>
                      <TableCell className="tabular-nums">−{Number(s.percent)}%</TableCell>
                      <TableCell className="text-xs">
                        <div>{formatDateTime(s.starts_at, lang)} → {formatDateTime(s.ends_at, lang)}</div>
                        {st === "running" && (
                          <div className="mt-1.5" aria-label={t("sales.countdown")}>
                            <Countdown endsAt={s.ends_at} size="sm" />
                          </div>
                        )}
                      </TableCell>
                      <TableCell><Badge variant={statusVariant(st)}>{label[st]}</Badge></TableCell>
                      <TableCell className="text-right">
                        <Button size="icon" variant="ghost" aria-label={t("sales.duplicate")}
                          onClick={() => { setProductQ(""); setEdit({ id: null, f: duplicateSaleForm(s) }); }}>
                          <CopyIcon aria-hidden />
                        </Button>
                        <Button size="icon" variant="ghost" aria-label={t("common.edit")}
                          onClick={() => setEdit({
                            id: s.id,
                            f: {
                              name: s.name,
                              percent: String(Number(s.percent)),
                              product_ids: s.product_ids,
                              group_ids: s.group_ids,
                              starts: toLocalInput(s.starts_at),
                              ends: toLocalInput(s.ends_at),
                              enabled: s.enabled,
                            },
                          })}>
                          <PencilSimpleIcon aria-hidden />
                        </Button>
                        <Button size="icon" variant="ghost" aria-label={t("common.delete")} onClick={() => setDel(s)}>
                          <TrashIcon aria-hidden />
                        </Button>
                      </TableCell>
                    </TableRow>
                  );
                })}
              </TableBody>
            </Table>
          )}
        </>
      )}
      <Dialog open={!!edit} onOpenChange={(o) => { if (!o) { setEdit(null); setProductQ(""); } }}>
        <DialogContent className="max-h-[90vh] overflow-y-auto">
          <DialogHeader><DialogTitle>{edit?.id ? t("sales.edit") : t("sales.add")}</DialogTitle></DialogHeader>
          {edit && (
            <form id="sale-form" className="grid gap-3" onSubmit={(e) => { e.preventDefault(); if (saleFormValid(edit.f)) save.mutate(edit); }}>
              <Field id="sl-name" label={t("sales.name")} required maxLength={80} placeholder={t("sales.name_placeholder")} value={edit.f.name} onChange={(e) => set({ name: e.target.value })} />
              <Field id="sl-pct" label={t("sales.percent")} inputMode="decimal" value={edit.f.percent} onChange={(e) => set({ percent: e.target.value.replace(",", ".") })} />
              <div className="grid gap-3 sm:grid-cols-2">
                <Field id="sl-start" label={t("sales.starts")} type="datetime-local" value={edit.f.starts} onChange={(e) => set({ starts: e.target.value })} />
                <Field id="sl-end" label={t("sales.ends")} type="datetime-local" value={edit.f.ends} onChange={(e) => set({ ends: e.target.value })} />
              </div>
              <fieldset className="grid gap-2">
                <legend className="mb-1 text-sm font-medium">{t("sales.groups")}</legend>
                {groups.map((g) => (
                  <div key={g.id} className="flex items-center gap-2">
                    <Checkbox id={`sl-g-${g.id}`} checked={edit.f.group_ids.includes(g.id)} onCheckedChange={(v) => set({ group_ids: toggle(edit.f.group_ids, g.id, v === true) })} />
                    <Label htmlFor={`sl-g-${g.id}`}>{g.name}</Label>
                  </div>
                ))}
              </fieldset>
              <fieldset className="grid gap-2">
                <legend className="mb-1 text-sm font-medium">{t("sales.products")}</legend>
                <Input
                  value={productQ}
                  onChange={(e) => setProductQ(e.target.value)}
                  placeholder={t("sales.search_products")}
                  aria-label={t("sales.search_products")}
                  className="mb-1"
                />
                <div className="grid max-h-48 gap-2 overflow-y-auto">
                  {filteredProducts.map((p) => (
                    <div key={p.id} className="flex items-center gap-2">
                      <Checkbox id={`sl-p-${p.id}`} checked={edit.f.product_ids.includes(p.id)} onCheckedChange={(v) => set({ product_ids: toggle(edit.f.product_ids, p.id, v === true) })} />
                      <Label htmlFor={`sl-p-${p.id}`}>{p.name}</Label>
                    </div>
                  ))}
                  {filteredProducts.length === 0 && <p className="text-sm text-muted-foreground">{t("sales.no_products")}</p>}
                </div>
              </fieldset>
              <div className="flex items-center gap-2"><Switch id="sl-on" checked={edit.f.enabled} onCheckedChange={(v) => set({ enabled: v })} /><Label htmlFor="sl-on">{t("sales.enabled")}</Label></div>
              <p className="text-xs text-muted-foreground">{t("sales.hint")}</p>
              {!saleFormValid(edit.f) && <p role="alert" className="text-sm text-destructive">{t("error.sale_invalid")}</p>}
            </form>
          )}
          <DialogFooter><Button type="submit" form="sale-form" disabled={!edit || !saleFormValid(edit.f) || save.isPending}>{t("common.save")}</Button></DialogFooter>
        </DialogContent>
      </Dialog>
      <AlertDialog open={!!del} onOpenChange={(o) => !o && setDel(null)}>
        <AlertDialogContent>
          <AlertDialogHeader>
            <AlertDialogTitle>{t("sales.confirm_delete", { name: del?.name ?? "" })}</AlertDialogTitle>
            <AlertDialogDescription>{t("sales.confirm_delete_hint")}</AlertDialogDescription>
          </AlertDialogHeader>
          <AlertDialogFooter>
            <AlertDialogCancel>{t("common.cancel")}</AlertDialogCancel>
            <AlertDialogAction onClick={() => { if (del) remove.mutate(del.id); setDel(null); }}>{t("common.delete")}</AlertDialogAction>
          </AlertDialogFooter>
        </AlertDialogContent>
      </AlertDialog>
    </div>
  );
}
