import { type FormEvent, useState } from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { MegaphoneIcon, PencilSimpleIcon, PlusIcon, TrashIcon } from "@phosphor-icons/react";
import { toast } from "sonner";
import { PageHeader } from "@/components/PageHeader";
import { ConfirmAction } from "@/components/ConfirmAction";
import { FormError } from "@/components/Field";
import { ListCard } from "@/components/ListPage";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Card, CardHeader, CardTitle } from "@/components/ui/card";
import { Checkbox } from "@/components/ui/checkbox";
import { Dialog, DialogContent, DialogFooter, DialogHeader, DialogTitle } from "@/components/ui/dialog";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import { Switch } from "@/components/ui/switch";
import { Textarea } from "@/components/ui/textarea";
import { api, ApiError } from "@/lib/api";
import { formatDateTime } from "@/lib/format";
import { useI18n } from "@/lib/i18n";
import type { TranslationKey } from "@/lib/i18n-core";

const TONE_LABEL: Record<string, TranslationKey> = {
  info: "banners.tone_info",
  success: "banners.tone_success",
  warning: "banners.tone_warning",
  danger: "banners.tone_danger",
};

function useSave(prefix: string[], onDone: () => void) {
  const qc = useQueryClient();
  const { t, tCode } = useI18n();
  const [error, setError] = useState<string | null>(null);
  const m = useMutation({
    mutationFn: ({ path, method, body }: { path: string; method: string; body?: unknown }) => api<unknown>(path, { method, body }),
    onSuccess: () => { setError(null); toast.success(t("common.saved")); void qc.invalidateQueries({ queryKey: prefix }); onDone(); },
    onError: (e) => setError(e instanceof ApiError ? tCode(e.code) : t("error.internal")),
  });
  return { run: (path: string, method: string, body?: unknown) => m.mutate({ path, method, body }), pending: m.isPending, error, reset: () => setError(null) };
}

interface Banner {
  id: string;
  title: string;
  body: string;
  tone: string;
  link_url: string;
  link_label: string;
  starts_at: string | null;
  ends_at: string | null;
  is_active: boolean;
  dismissible: boolean;
  sort_order: number;
  created_at: string;
}

type Draft = {
  title: string;
  body: string;
  tone: string;
  link_url: string;
  link_label: string;
  starts_at: string;
  ends_at: string;
  is_active: boolean;
  dismissible: boolean;
  sort_order: number;
};

const EMPTY: Draft = {
  title: "",
  body: "",
  tone: "info",
  link_url: "",
  link_label: "",
  starts_at: "",
  ends_at: "",
  is_active: true,
  dismissible: true,
  sort_order: 0,
};

function pad(n: number): string {
  return String(n).padStart(2, "0");
}

function toLocalInput(iso: string | null | undefined): string {
  if (!iso) return "";
  const d = new Date(iso);
  if (Number.isNaN(d.getTime())) return "";
  return `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())}T${pad(d.getHours())}:${pad(d.getMinutes())}`;
}

function fromLocalInput(v: string): string | null {
  const t = v.trim();
  if (!t) return null;
  const d = new Date(t);
  if (Number.isNaN(d.getTime())) return null;
  return d.toISOString();
}

/** Admin CRUD for client-area banners (operational alerts above the client shell). */
export function AdminClientBannersPage() {
  const { t, lang } = useI18n();
  const { data, isLoading } = useQuery({
    queryKey: ["admin", "client-banners"],
    queryFn: () => api<{ items: Banner[] }>("/admin/client-banners"),
  });
  const [edit, setEdit] = useState<{ id?: string; d: Draft } | null>(null);
  const save = useSave(["admin", "client-banners"], () => setEdit(null));
  const open = (b?: Banner) => {
    save.reset();
    setEdit({
      id: b?.id,
      d: b
        ? {
            title: b.title,
            body: b.body,
            tone: b.tone,
            link_url: b.link_url,
            link_label: b.link_label,
            starts_at: toLocalInput(b.starts_at),
            ends_at: toLocalInput(b.ends_at),
            is_active: b.is_active,
            dismissible: b.dismissible,
            sort_order: b.sort_order,
          }
        : { ...EMPTY },
    });
  };
  const set = <K extends keyof Draft>(k: K, v: Draft[K]) => setEdit((x) => (x ? { ...x, d: { ...x.d, [k]: v } } : x));
  const submit = (e: FormEvent) => {
    e.preventDefault();
    if (!edit) return;
    const body = {
      title: edit.d.title,
      body: edit.d.body,
      tone: edit.d.tone,
      link_url: edit.d.link_url,
      link_label: edit.d.link_label,
      starts_at: fromLocalInput(edit.d.starts_at),
      ends_at: fromLocalInput(edit.d.ends_at),
      is_active: edit.d.is_active,
      dismissible: edit.d.dismissible,
      sort_order: Number(edit.d.sort_order) || 0,
    };
    save.run(edit.id ? `/admin/client-banners/${edit.id}` : "/admin/client-banners", edit.id ? "PUT" : "POST", body);
  };
  return (
    <div className="flex flex-col gap-6">
      <PageHeader title={t("banners.title")} description={t("banners.description")} />
      <Card>
        <CardHeader className="flex flex-row flex-wrap items-center justify-between gap-2">
          <CardTitle>{t("banners.list")}</CardTitle>
          <Button size="sm" onClick={() => open()}><PlusIcon aria-hidden />{t("banners.new")}</Button>
        </CardHeader>
      </Card>
      <ListCard<Banner>
        rows={data?.items}
        rowKey={(b) => b.id}
        loading={isLoading}
        emptyIcon={MegaphoneIcon}
        emptyTitle={t("banners.empty")}
        columns={[
          { header: t("banners.col_title"), cell: (b) => <span className="font-medium">{b.title}</span>, primary: true },
          { header: t("banners.col_tone"), cell: (b) => <Badge variant="secondary">{t(TONE_LABEL[b.tone] ?? "banners.tone_info")}</Badge> },
          {
            header: t("banners.col_status"),
            cell: (b) => (b.is_active ? <Badge variant="secondary">{t("banners.active")}</Badge> : <Badge variant="outline">{t("banners.inactive")}</Badge>),
          },
          { header: t("banners.col_window"), cell: (b) => <span className="text-xs text-muted-foreground">{b.starts_at || b.ends_at ? `${b.starts_at ? formatDateTime(b.starts_at, lang) : "…"} → ${b.ends_at ? formatDateTime(b.ends_at, lang) : "…"}` : t("banners.always")}</span> },
          {
            header: "",
            className: "text-right",
            cell: (b) => (
              <span className="inline-flex gap-1">
                <Button size="icon" variant="ghost" aria-label={t("common.edit")} onClick={() => open(b)}><PencilSimpleIcon aria-hidden /></Button>
                <ConfirmAction description={t("banners.delete_confirm")} confirmLabel={t("common.delete")} onConfirm={() => save.run(`/admin/client-banners/${b.id}`, "DELETE")}>
                  <Button size="icon" variant="ghost" aria-label={t("common.delete")}><TrashIcon aria-hidden /></Button>
                </ConfirmAction>
              </span>
            ),
          },
        ]}
      />
      <Dialog open={!!edit} onOpenChange={(o) => !o && setEdit(null)}>
        <DialogContent className="sm:max-w-xl">
          <DialogHeader><DialogTitle>{edit?.id ? t("banners.edit") : t("banners.new")}</DialogTitle></DialogHeader>
          {edit && (
            <form className="flex flex-col gap-4" onSubmit={submit}>
              <div className="grid gap-2">
                <Label htmlFor="bn-title">{t("banners.field_title")}</Label>
                <Input id="bn-title" required maxLength={200} value={edit.d.title} onChange={(e) => set("title", e.target.value)} />
              </div>
              <div className="grid gap-2">
                <Label htmlFor="bn-body">{t("banners.field_body")}</Label>
                <Textarea id="bn-body" rows={4} maxLength={2000} value={edit.d.body} onChange={(e) => set("body", e.target.value)} />
              </div>
              <div className="grid gap-4 sm:grid-cols-2">
                <div className="grid gap-2">
                  <Label htmlFor="bn-tone">{t("banners.field_tone")}</Label>
                  <Select value={edit.d.tone} onValueChange={(v) => set("tone", v)}>
                    <SelectTrigger id="bn-tone"><SelectValue /></SelectTrigger>
                    <SelectContent>
                      {(["info", "success", "warning", "danger"] as const).map((tone) => (
                        <SelectItem key={tone} value={tone}>{t(TONE_LABEL[tone]!)}</SelectItem>
                      ))}
                    </SelectContent>
                  </Select>
                </div>
                <div className="grid gap-2">
                  <Label htmlFor="bn-sort">{t("banners.field_sort")}</Label>
                  <Input id="bn-sort" type="number" value={edit.d.sort_order} onChange={(e) => set("sort_order", Number(e.target.value) || 0)} />
                </div>
              </div>
              <div className="grid gap-4 sm:grid-cols-2">
                <div className="grid gap-2">
                  <Label htmlFor="bn-link">{t("banners.field_link")}</Label>
                  <Input id="bn-link" maxLength={500} placeholder="/status" value={edit.d.link_url} onChange={(e) => set("link_url", e.target.value)} />
                </div>
                <div className="grid gap-2">
                  <Label htmlFor="bn-link-label">{t("banners.field_link_label")}</Label>
                  <Input id="bn-link-label" maxLength={80} value={edit.d.link_label} onChange={(e) => set("link_label", e.target.value)} />
                </div>
              </div>
              <div className="grid gap-4 sm:grid-cols-2">
                <div className="grid gap-2">
                  <Label htmlFor="bn-start">{t("banners.field_starts")}</Label>
                  <Input id="bn-start" type="datetime-local" value={edit.d.starts_at} onChange={(e) => set("starts_at", e.target.value)} />
                </div>
                <div className="grid gap-2">
                  <Label htmlFor="bn-end">{t("banners.field_ends")}</Label>
                  <Input id="bn-end" type="datetime-local" value={edit.d.ends_at} onChange={(e) => set("ends_at", e.target.value)} />
                </div>
              </div>
              <div className="flex flex-col gap-3 sm:flex-row sm:items-center sm:justify-between">
                <div className="flex items-center gap-2">
                  <Switch id="bn-active" checked={edit.d.is_active} onCheckedChange={(v) => set("is_active", v)} />
                  <Label htmlFor="bn-active">{t("banners.field_active")}</Label>
                </div>
                <div className="flex items-center gap-2">
                  <Checkbox id="bn-dismiss" checked={edit.d.dismissible} onCheckedChange={(c) => set("dismissible", c === true)} />
                  <Label htmlFor="bn-dismiss">{t("banners.field_dismissible")}</Label>
                </div>
              </div>
              <FormError message={save.error} />
              <DialogFooter><Button type="submit" disabled={save.pending}>{t("common.save")}</Button></DialogFooter>
            </form>
          )}
        </DialogContent>
      </Dialog>
    </div>
  );
}
