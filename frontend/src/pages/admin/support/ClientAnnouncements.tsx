import { useState } from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { MegaphoneIcon, PencilSimpleIcon, PlusIcon, TrashIcon } from "@phosphor-icons/react";
import { toast } from "sonner";
import { EmptyState } from "@/components/EmptyState";
import { Field } from "@/components/Field";
import { LoadError } from "@/components/LoadError";
import { PageHeader } from "@/components/PageHeader";
import { AlertDialog, AlertDialogAction, AlertDialogCancel, AlertDialogContent, AlertDialogDescription, AlertDialogFooter, AlertDialogHeader, AlertDialogTitle } from "@/components/ui/alert-dialog";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Dialog, DialogContent, DialogFooter, DialogHeader, DialogTitle } from "@/components/ui/dialog";
import { Label } from "@/components/ui/label";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import { Skeleton } from "@/components/ui/skeleton";
import { Switch } from "@/components/ui/switch";
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from "@/components/ui/table";
import { Textarea } from "@/components/ui/textarea";
import { api, ApiError } from "@/lib/api";
import {
  announcementStatus,
  formValid,
  fromLocalInput,
  toLocalInput,
  type AnnouncementTone,
  type ClientAnnouncement,
} from "@/lib/clientAnnouncements";
import { formatDateTime } from "@/lib/format";
import { useI18n } from "@/lib/i18n";

type Form = {
  title: string;
  body: string;
  tone: AnnouncementTone;
  link_url: string;
  starts: string;
  ends: string;
  enabled: boolean;
  dismissible: boolean;
  sort_order: string;
};

function blank(): Form {
  const now = new Date();
  const end = new Date(now.getTime() + 7 * 86_400_000);
  return {
    title: "",
    body: "",
    tone: "info",
    link_url: "",
    starts: toLocalInput(now.toISOString()),
    ends: toLocalInput(end.toISOString()),
    enabled: true,
    dismissible: true,
    sort_order: "0",
  };
}

function fromRow(a: ClientAnnouncement): Form {
  return {
    title: a.title,
    body: a.body,
    tone: a.tone,
    link_url: a.link_url,
    starts: toLocalInput(a.starts_at),
    ends: toLocalInput(a.ends_at),
    enabled: a.enabled,
    dismissible: a.dismissible,
    sort_order: String(a.sort_order),
  };
}

/** Admin CRUD for timed client-area announcement banners. */
export function AdminClientAnnouncementsPage() {
  const { t, tCode, lang } = useI18n();
  const qc = useQueryClient();
  const q = useQuery({ queryKey: ["admin", "client-announcements"], queryFn: () => api<{ items: ClientAnnouncement[] }>("/admin/client-announcements") });
  const [edit, setEdit] = useState<{ id: string | null; f: Form } | null>(null);
  const [del, setDel] = useState<ClientAnnouncement | null>(null);
  const fail = (e: unknown) => toast.error(e instanceof ApiError ? tCode(e.code) : t("error.internal"));
  const refresh = () => {
    void qc.invalidateQueries({ queryKey: ["admin", "client-announcements"] });
    void qc.invalidateQueries({ queryKey: ["client", "announcements", "active"] });
  };
  const save = useMutation({
    mutationFn: ({ id, f }: { id: string | null; f: Form }) => api<ClientAnnouncement>(id ? `/admin/client-announcements/${id}` : "/admin/client-announcements", {
      method: id ? "PUT" : "POST",
      body: {
        title: f.title.trim(),
        body: f.body.trim(),
        tone: f.tone,
        link_url: f.link_url.trim(),
        starts_at: fromLocalInput(f.starts),
        ends_at: fromLocalInput(f.ends),
        enabled: f.enabled,
        dismissible: f.dismissible,
        sort_order: Number(f.sort_order) || 0,
      },
    }),
    onSuccess: () => { setEdit(null); refresh(); toast.success(t("common.saved")); },
    onError: fail,
  });
  const remove = useMutation({
    mutationFn: (id: string) => api(`/admin/client-announcements/${id}`, { method: "DELETE" }),
    onSuccess: refresh,
    onError: fail,
  });
  const set = (p: Partial<Form>) => setEdit((e) => (e ? { ...e, f: { ...e.f, ...p } } : e));
  const label = {
    running: t("client_announcements.running"),
    scheduled: t("client_announcements.scheduled"),
    ended: t("client_announcements.ended"),
    off: t("client_announcements.off"),
  };
  return (
    <div className="flex flex-col gap-6">
      <PageHeader
        title={t("client_announcements.title")}
        description={t("client_announcements.description")}
        actions={<Button onClick={() => setEdit({ id: null, f: blank() })}><PlusIcon aria-hidden />{t("client_announcements.add")}</Button>}
      />
      {q.isError && !q.data ? <LoadError retry={() => void q.refetch()} /> : !q.data ? <Skeleton className="h-40 w-full" /> : q.data.items.length === 0 ? (
        <EmptyState icon={MegaphoneIcon} title={t("client_announcements.empty")} />
      ) : (
        <Table>
          <TableHeader>
            <TableRow>
              <TableHead>{t("client_announcements.col_title")}</TableHead>
              <TableHead>{t("client_announcements.window")}</TableHead>
              <TableHead>{t("client_announcements.status")}</TableHead>
              <TableHead />
            </TableRow>
          </TableHeader>
          <TableBody>
            {q.data.items.map((a) => {
              const st = announcementStatus(a);
              return (
                <TableRow key={a.id}>
                  <TableCell className="font-medium">
                    {a.title}
                    <div className="line-clamp-1 text-xs text-muted-foreground">{a.body}</div>
                  </TableCell>
                  <TableCell className="text-xs">{formatDateTime(a.starts_at, lang)} → {formatDateTime(a.ends_at, lang)}</TableCell>
                  <TableCell><Badge variant={st === "running" ? "secondary" : "outline"}>{label[st]}</Badge></TableCell>
                  <TableCell className="text-right">
                    <Button size="icon" variant="ghost" aria-label={t("common.edit")} onClick={() => setEdit({ id: a.id, f: fromRow(a) })}><PencilSimpleIcon aria-hidden /></Button>
                    <Button size="icon" variant="ghost" aria-label={t("common.delete")} onClick={() => setDel(a)}><TrashIcon aria-hidden /></Button>
                  </TableCell>
                </TableRow>
              );
            })}
          </TableBody>
        </Table>
      )}
      <Dialog open={!!edit} onOpenChange={(o) => !o && setEdit(null)}>
        <DialogContent className="max-h-[90vh] overflow-y-auto sm:max-w-xl">
          <DialogHeader><DialogTitle>{edit?.id ? t("client_announcements.edit") : t("client_announcements.add")}</DialogTitle></DialogHeader>
          {edit && (
            <form id="ca-form" className="grid gap-3" onSubmit={(e) => { e.preventDefault(); if (formValid(edit.f)) save.mutate(edit); }}>
              <Field id="ca-title" label={t("client_announcements.col_title")} required maxLength={200} value={edit.f.title} onChange={(e) => set({ title: e.target.value })} />
              <div className="flex flex-col gap-2">
                <Label htmlFor="ca-body">{t("client_announcements.body")}</Label>
                <Textarea id="ca-body" rows={5} maxLength={5000} required value={edit.f.body} onChange={(e) => set({ body: e.target.value })} />
              </div>
              <div className="grid gap-3 sm:grid-cols-2">
                <div className="flex flex-col gap-2">
                  <Label htmlFor="ca-tone">{t("client_announcements.tone")}</Label>
                  <Select value={edit.f.tone} onValueChange={(v) => set({ tone: v as AnnouncementTone })}>
                    <SelectTrigger id="ca-tone" className="w-full"><SelectValue /></SelectTrigger>
                    <SelectContent>
                      <SelectItem value="info">{t("client_announcements.tone_info")}</SelectItem>
                      <SelectItem value="success">{t("client_announcements.tone_success")}</SelectItem>
                      <SelectItem value="warning">{t("client_announcements.tone_warning")}</SelectItem>
                      <SelectItem value="danger">{t("client_announcements.tone_danger")}</SelectItem>
                    </SelectContent>
                  </Select>
                </div>
                <Field id="ca-link" label={t("client_announcements.link")} maxLength={500} value={edit.f.link_url} onChange={(e) => set({ link_url: e.target.value })} placeholder="https://… or /path" />
              </div>
              <div className="grid gap-3 sm:grid-cols-2">
                <Field id="ca-start" label={t("client_announcements.starts")} type="datetime-local" value={edit.f.starts} onChange={(e) => set({ starts: e.target.value })} />
                <Field id="ca-end" label={t("client_announcements.ends")} type="datetime-local" value={edit.f.ends} onChange={(e) => set({ ends: e.target.value })} />
              </div>
              <Field id="ca-sort" label={t("client_announcements.sort")} inputMode="numeric" value={edit.f.sort_order} onChange={(e) => set({ sort_order: e.target.value })} />
              <div className="flex flex-wrap gap-4">
                <div className="flex items-center gap-2"><Switch id="ca-on" checked={edit.f.enabled} onCheckedChange={(v) => set({ enabled: v })} /><Label htmlFor="ca-on">{t("client_announcements.enabled")}</Label></div>
                <div className="flex items-center gap-2"><Switch id="ca-dismiss" checked={edit.f.dismissible} onCheckedChange={(v) => set({ dismissible: v })} /><Label htmlFor="ca-dismiss">{t("client_announcements.dismissible")}</Label></div>
              </div>
              {!formValid(edit.f) && <p role="alert" className="text-sm text-destructive">{t("error.client_announcement_invalid")}</p>}
            </form>
          )}
          <DialogFooter><Button type="submit" form="ca-form" disabled={!edit || !formValid(edit.f) || save.isPending}>{t("common.save")}</Button></DialogFooter>
        </DialogContent>
      </Dialog>
      <AlertDialog open={!!del} onOpenChange={(o) => !o && setDel(null)}>
        <AlertDialogContent>
          <AlertDialogHeader>
            <AlertDialogTitle>{t("client_announcements.confirm_delete", { title: del?.title ?? "" })}</AlertDialogTitle>
            <AlertDialogDescription>{t("client_announcements.confirm_delete_hint")}</AlertDialogDescription>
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
import { useMemo, useState } from "react";
import { InfoIcon, CheckCircleIcon, WarningIcon, XCircleIcon, MegaphoneIcon, PencilSimpleIcon, PlusIcon, TrashIcon } from "@phosphor-icons/react";
  filterByStatus,
  type ClientAnnouncementStatus,
import { cn } from "@/lib/utils";
type StatusFilter = ClientAnnouncementStatus | "all";
const TONE_ICON: Record<AnnouncementTone, typeof InfoIcon> = {
  info: InfoIcon,
  success: CheckCircleIcon,
  warning: WarningIcon,
  danger: XCircleIcon,
const TONE_PREVIEW: Record<AnnouncementTone, string> = {
  info: "border-primary/40 bg-primary/10",
  success: "border-success/40 bg-success/10",
  warning: "border-warning/40 bg-warning/10",
  danger: "border-destructive/40 bg-destructive/10",
  const [filter, setFilter] = useState<StatusFilter>("all");
  const label: Record<ClientAnnouncementStatus, string> = {
  const toneLabel: Record<AnnouncementTone, string> = {
    info: t("client_announcements.tone_info"),
    success: t("client_announcements.tone_success"),
    warning: t("client_announcements.tone_warning"),
    danger: t("client_announcements.tone_danger"),
  const filters: StatusFilter[] = ["all", "running", "scheduled", "ended", "off"];
  const rows = useMemo(() => filterByStatus(q.data?.items ?? [], filter), [q.data?.items, filter]);
      {q.isError && !q.data ? <LoadError retry={() => void q.refetch()} /> : !q.data ? <Skeleton className="h-40 w-full" /> : (
        <>
          <div className="flex flex-wrap gap-2" role="tablist" aria-label={t("client_announcements.status")}>
            {filters.map((f) => (
              <Button
                key={f}
                size="sm"
                variant={filter === f ? "secondary" : "outline"}
                role="tab"
                aria-selected={filter === f}
                onClick={() => setFilter(f)}
              >
                {f === "all" ? t("client_announcements.filter_all") : label[f]}
                <span className="ms-1 text-muted-foreground">
                  ({f === "all" ? q.data.items.length : filterByStatus(q.data.items, f).length})
                </span>
              </Button>
            ))}
          </div>
          {rows.length === 0 ? (
            <EmptyState icon={MegaphoneIcon} title={q.data.items.length === 0 ? t("client_announcements.empty") : t("client_announcements.empty_filter")} />
          ) : (
            <Table>
              <TableHeader>
                <TableRow>
                  <TableHead>{t("client_announcements.col_title")}</TableHead>
                  <TableHead>{t("client_announcements.col_tone")}</TableHead>
                  <TableHead>{t("client_announcements.window")}</TableHead>
                  <TableHead>{t("client_announcements.status")}</TableHead>
                  <TableHead />
              </TableHeader>
              <TableBody>
                {rows.map((a) => {
                  const st = announcementStatus(a);
                  const ToneIcon = TONE_ICON[a.tone] ?? InfoIcon;
                  return (
                    <TableRow key={a.id}>
                      <TableCell className="font-medium">
                        {a.title}
                        <div className="line-clamp-1 text-xs text-muted-foreground">{a.body}</div>
                      </TableCell>
                      <TableCell>
                        <Badge variant="outline" className="gap-1 font-normal">
                          <ToneIcon aria-hidden className="size-3.5" />
                          {toneLabel[a.tone] ?? a.tone}
                        </Badge>
                      </TableCell>
                      <TableCell className="text-xs">{formatDateTime(a.starts_at, lang)} → {formatDateTime(a.ends_at, lang)}</TableCell>
                      <TableCell><Badge variant={st === "running" ? "secondary" : "outline"}>{label[st]}</Badge></TableCell>
                      <TableCell className="text-right">
                        <Button size="icon" variant="ghost" aria-label={t("common.edit")} onClick={() => setEdit({ id: a.id, f: fromRow(a) })}><PencilSimpleIcon aria-hidden /></Button>
                        <Button size="icon" variant="ghost" aria-label={t("common.delete")} onClick={() => setDel(a)}><TrashIcon aria-hidden /></Button>
                      </TableCell>
                    </TableRow>
                  );
                })}
              </TableBody>
            </Table>
        </>
                <Label>{t("client_announcements.preview")}</Label>
                <div
                  data-testid="client-announcement-preview"
                  className={cn("flex items-start gap-2 rounded-md border py-2 pr-1 pl-3 text-sm", TONE_PREVIEW[edit.f.tone])}
                >
                  {(() => { const Icon = TONE_ICON[edit.f.tone]; return <Icon aria-hidden className="mt-0.5 size-5 shrink-0" />; })()}
                  <div className="min-w-0 flex-1">
                    <p className="font-medium">{edit.f.title.trim() || t("client_announcements.col_title")}</p>
                    <p className="whitespace-pre-wrap break-words text-muted-foreground">{edit.f.body.trim() || t("client_announcements.body")}</p>
                  </div>
