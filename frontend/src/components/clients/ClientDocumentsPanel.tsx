import { useState } from "react";
import { ConfirmAction } from "@/components/ConfirmAction";
import { FormError } from "@/components/Field";
import { ResponsiveTable } from "@/components/ResponsiveTable";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Checkbox } from "@/components/ui/checkbox";
import { Dialog, DialogContent, DialogFooter, DialogHeader, DialogTitle, DialogTrigger } from "@/components/ui/dialog";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { CLIENT_DOCUMENT_ACCEPT, CLIENT_DOCUMENT_MAX, type ClientDocument } from "@/lib/clientDocuments";
import { api, ApiError } from "@/lib/api";
import { formatDate } from "@/lib/format";
import { useI18n } from "@/lib/i18n";
import { fileSize } from "@/lib/p2";
import { DownloadSimpleIcon, TrashIcon, UploadSimpleIcon } from "@phosphor-icons/react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";

function UploadDialog({
  customerId,
  onDone,
}: {
  customerId?: string;
  onDone: () => void;
}) {
  const { t, tCode } = useI18n();
  const [open, setOpen] = useState(false);
  const [title, setTitle] = useState("");
  const [description, setDescription] = useState("");
  const [adminOnly, setAdminOnly] = useState(false);
  const [file, setFile] = useState<File | null>(null);
  const [error, setError] = useState<string | null>(null);
  const staff = !!customerId;
  const up = useMutation({
    mutationFn: () => {
      if (!file) throw new ApiError(422, "error.validation", "");
      if (file.size > CLIENT_DOCUMENT_MAX) throw new ApiError(400, "error.client_document.too_large", "");
      const q = new URLSearchParams({ title, description, filename: file.name });
      if (staff && adminOnly) q.set("admin_only", "true");
      const path = staff
        ? `/admin/customers/${encodeURIComponent(customerId!)}/documents?${q}`
        : `/client/documents?${q}`;
      return api(path, { method: "POST", raw: new Blob([file], { type: "application/octet-stream" }) });
    },
    onSuccess: () => {
      setOpen(false);
      setFile(null);
      setTitle("");
      setDescription("");
      setAdminOnly(false);
      setError(null);
      onDone();
    },
    onError: (e) => setError(e instanceof ApiError ? tCode(e.code) : t("error.internal")),
  });
  return (
    <Dialog open={open} onOpenChange={setOpen}>
      <DialogTrigger asChild>
        <Button size="sm"><UploadSimpleIcon aria-hidden />{t("client_documents.upload")}</Button>
      </DialogTrigger>
      <DialogContent className="max-h-[90dvh] overflow-y-auto">
        <DialogHeader><DialogTitle>{t("client_documents.upload")}</DialogTitle></DialogHeader>
        <form className="grid gap-4" onSubmit={(e) => { e.preventDefault(); up.mutate(); }}>
          <FormError message={error} />
          <div className="grid gap-2">
            <Label htmlFor="cd-title">{t("client_documents.name")}</Label>
            <Input id="cd-title" required maxLength={200} value={title} onChange={(e) => setTitle(e.target.value)} />
          </div>
          <div className="grid gap-2">
            <Label htmlFor="cd-desc">{t("billing.description")}</Label>
            <Input id="cd-desc" maxLength={2000} value={description} onChange={(e) => setDescription(e.target.value)} />
          </div>
          <div className="grid gap-2">
            <Label htmlFor="cd-file">{t("client_documents.file")}</Label>
            <Input id="cd-file" type="file" required accept={CLIENT_DOCUMENT_ACCEPT} onChange={(e) => setFile(e.target.files?.[0] ?? null)} />
            <p className="text-sm text-muted-foreground">{t("client_documents.limits")}</p>
          </div>
          {staff && (
            <div className="flex items-start gap-2 text-sm">
              <Checkbox id="cd-admin-only" checked={adminOnly} onCheckedChange={(v) => setAdminOnly(!!v)} className="mt-0.5" />
              <Label htmlFor="cd-admin-only" className="font-normal">
                <span className="font-medium">{t("client_documents.admin_only")}</span>
                <span className="block text-muted-foreground">{t("client_documents.admin_only_hint")}</span>
              </Label>
            </div>
          )}
          <DialogFooter><Button type="submit" disabled={up.isPending}>{t("client_documents.upload")}</Button></DialogFooter>
        </form>
      </DialogContent>
    </Dialog>
  );
}

/** Staff panel for a customer profile, or the client's own documents page body. */
export function ClientDocumentsPanel({ customerId }: { customerId?: string }) {
  const { t, tCode, lang } = useI18n();
  const qc = useQueryClient();
  const [error, setError] = useState<string | null>(null);
  const staff = !!customerId;
  const key = staff
    ? ["admin", "customers", customerId, "documents"] as const
    : ["client", "documents"] as const;
  const path = staff
    ? `/admin/customers/${encodeURIComponent(customerId!)}/documents`
    : "/client/documents";
  const { data, isLoading } = useQuery({
    queryKey: key,
    queryFn: () => api<{ items: ClientDocument[] }>(path),
  });
  const refresh = () => void qc.invalidateQueries({ queryKey: key });
  const del = useMutation({
    mutationFn: (id: string) => api(`${path}/${id}`, { method: "DELETE" }),
    onSuccess: refresh,
    onError: (e) => setError(e instanceof ApiError ? tCode(e.code) : t("error.internal")),
  });
  const toggle = useMutation({
    mutationFn: ({ id, admin_only }: { id: string; admin_only: boolean }) =>
      api(`${path}/${id}`, { method: "PATCH", body: { admin_only } }),
    onSuccess: refresh,
    onError: (e) => setError(e instanceof ApiError ? tCode(e.code) : t("error.internal")),
  });
  const items = data?.items ?? [];
  const columns = [
    {
      header: t("client_documents.name"),
      primary: true as const,
      cell: (d: ClientDocument) => (
        <div>
          <p className="font-medium">{d.title}</p>
          <p className="font-mono text-xs text-muted-foreground">{d.filename}</p>
          {d.description ? <p className="text-sm text-muted-foreground">{d.description}</p> : null}
        </div>
      ),
    },
    { header: t("client_documents.size"), cell: (d: ClientDocument) => fileSize(d.size_bytes) },
    ...(staff
      ? [{
          header: t("client_documents.admin_only"),
          cell: (d: ClientDocument) => (
            <label className="flex items-center gap-2 text-sm">
              <Checkbox
                checked={d.admin_only}
                onCheckedChange={(v) => toggle.mutate({ id: d.id, admin_only: !!v })}
                disabled={toggle.isPending}
              />
              {d.admin_only ? <Badge variant="secondary">{t("client_documents.admin_only")}</Badge> : null}
            </label>
          ),
        }]
      : []),
    { header: t("affiliate.date"), cell: (d: ClientDocument) => formatDate(d.created_at, lang) },
    {
      header: "",
      cell: (d: ClientDocument) => (
        <div className="flex justify-end gap-1">
          <Button asChild size="sm" variant="outline">
            <a href={`/api/v1${path}/${d.id}`} download={d.filename}>
              <DownloadSimpleIcon aria-hidden />{t("client_documents.download")}
            </a>
          </Button>
          {staff && (
            <ConfirmAction description={t("client_documents.delete_confirm", { name: d.title })} onConfirm={() => del.mutate(d.id)}>
              <Button size="icon" variant="ghost" aria-label={t("common.delete")}><TrashIcon aria-hidden /></Button>
            </ConfirmAction>
          )}
        </div>
      ),
    },
  ];
  return (
    <div className="grid gap-3">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <div>
          <h2 className="text-sm font-semibold">{t("client_documents.files")}</h2>
          <p className="text-sm text-muted-foreground">{t("client_documents.hint")}</p>
        </div>
        <UploadDialog customerId={customerId} onDone={refresh} />
      </div>
      <FormError message={error} />
      <ResponsiveTable
        rows={items}
        rowKey={(d) => d.id}
        loading={isLoading}
        emptyTitle={t("client_documents.empty")}
        columns={columns}
      />
    </div>
  );
}
