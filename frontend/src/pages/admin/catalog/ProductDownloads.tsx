import { useState } from "react";
import { ConfirmAction } from "@/components/ConfirmAction";
import { FormError } from "@/components/Field";
import { Button } from "@/components/ui/button";
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle, DialogTrigger } from "@/components/ui/dialog";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { api, ApiError } from "@/lib/api";
import { formatDate } from "@/lib/billing/billing";
import { useI18n } from "@/lib/i18n";
import { fileSize } from "@/lib/p2";
import { PRODUCT_DOWNLOAD_ACCEPT, PRODUCT_DOWNLOAD_MAX, type ProductDownload } from "@/lib/productDownloads";
import { DownloadSimpleIcon, LinkSimpleIcon, TrashIcon, UploadSimpleIcon } from "@phosphor-icons/react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";

/** Staff manage files/links attached to one catalog product. */
export function ProductDownloadsDialog({ productId, productName }: { productId: string; productName: string }) {
  const { t } = useI18n();
  const [open, setOpen] = useState(false);
  return (
    <Dialog open={open} onOpenChange={setOpen}>
      <DialogTrigger asChild>
        <Button size="sm" variant="outline"><DownloadSimpleIcon aria-hidden />{t("pdownloads.button")}</Button>
      </DialogTrigger>
      <DialogContent className="max-h-[90dvh] overflow-y-auto sm:max-w-2xl">
        <DialogHeader>
          <DialogTitle>{t("pdownloads.title", { name: productName })}</DialogTitle>
          <DialogDescription>{t("pdownloads.desc")}</DialogDescription>
        </DialogHeader>
        {open && <ProductDownloadsEditor productId={productId} />}
      </DialogContent>
    </Dialog>
  );
}

function ProductDownloadsEditor({ productId }: { productId: string }) {
  const { t, tCode, lang } = useI18n();
  const qc = useQueryClient();
  const key = ["admin", "product-downloads", productId];
  const [error, setError] = useState<string | null>(null);
  const q = useQuery({ queryKey: key, queryFn: () => api<{ items: ProductDownload[] }>(`/admin/catalog/products/${productId}/downloads`) });
  const refresh = () => void qc.invalidateQueries({ queryKey: key });
  const del = useMutation({
    mutationFn: (id: string) => api(`/admin/catalog/products/${productId}/downloads/${id}`, { method: "DELETE" }),
    onSuccess: refresh,
    onError: (e) => setError(e instanceof ApiError ? tCode(e.code) : t("error.internal")),
  });
  const items = q.data?.items ?? [];
  return (
    <div className="grid gap-4" data-testid="product-downloads">
      <FormError message={error} />
      <div className="flex flex-wrap gap-2">
        <UploadFileDialog productId={productId} onDone={refresh} />
        <AddLinkDialog productId={productId} onDone={refresh} />
      </div>
      {items.length === 0 && !q.isLoading ? (
        <p className="rounded-md border border-dashed p-4 text-center text-sm text-muted-foreground">{t("pdownloads.empty")}</p>
      ) : (
        <ul className="grid gap-2">
          {items.map((d) => (
            <li key={d.id} className="flex flex-wrap items-center justify-between gap-2 rounded-md border px-3 py-2 text-sm">
              <div className="min-w-0">
                <p className="truncate font-medium">{d.title}</p>
                <p className="truncate text-xs text-muted-foreground">
                  {d.kind === "link" ? d.url : d.filename}
                  {d.kind === "file" && d.size_bytes != null ? ` · ${fileSize(d.size_bytes)}` : ""}
                  {` · ${formatDate(d.created_at, lang)}`}
                </p>
              </div>
              <div className="flex gap-1">
                {d.kind === "file" ? (
                  <Button asChild size="sm" variant="outline">
                    <a href={`/api/v1/admin/catalog/products/${productId}/downloads/${d.id}`} download={d.filename ?? undefined}>
                      <DownloadSimpleIcon aria-hidden />{t("downloads.download")}
                    </a>
                  </Button>
                ) : (
                  <Button asChild size="sm" variant="outline">
                    <a href={d.url ?? "#"} target="_blank" rel="noreferrer">
                      <LinkSimpleIcon aria-hidden />{t("pdownloads.open_link")}
                    </a>
                  </Button>
                )}
                <ConfirmAction description={t("pdownloads.delete_confirm", { name: d.title })} onConfirm={() => del.mutate(d.id)}>
                  <Button size="icon" variant="ghost" aria-label={t("common.delete")}><TrashIcon aria-hidden /></Button>
                </ConfirmAction>
              </div>
            </li>
          ))}
        </ul>
      )}
    </div>
  );
}

function UploadFileDialog({ productId, onDone }: { productId: string; onDone: () => void }) {
  const { t, tCode } = useI18n();
  const [open, setOpen] = useState(false);
  const [title, setTitle] = useState("");
  const [description, setDescription] = useState("");
  const [file, setFile] = useState<File | null>(null);
  const [error, setError] = useState<string | null>(null);
  const up = useMutation({
    mutationFn: () => {
      if (!file) throw new ApiError(422, "error.validation", "");
      if (file.size > PRODUCT_DOWNLOAD_MAX) throw new ApiError(400, "error.product_download.too_large", "");
      const q = new URLSearchParams({ title, description, filename: file.name });
      return api(`/admin/catalog/products/${productId}/downloads?${q}`, {
        method: "POST",
        raw: new Blob([file], { type: "application/octet-stream" }),
      });
    },
    onSuccess: () => {
      setOpen(false);
      setTitle("");
      setDescription("");
      setFile(null);
      setError(null);
      onDone();
    },
    onError: (e) => setError(e instanceof ApiError ? tCode(e.code) : t("error.internal")),
  });
  return (
    <Dialog open={open} onOpenChange={setOpen}>
      <DialogTrigger asChild>
        <Button size="sm"><UploadSimpleIcon aria-hidden />{t("pdownloads.upload")}</Button>
      </DialogTrigger>
      <DialogContent>
        <DialogHeader><DialogTitle>{t("pdownloads.upload")}</DialogTitle></DialogHeader>
        <form className="grid gap-4" onSubmit={(e) => { e.preventDefault(); up.mutate(); }}>
          <FormError message={error} />
          <div className="grid gap-2"><Label htmlFor="pd-dl-title">{t("downloads.name")}</Label><Input id="pd-dl-title" required maxLength={200} value={title} onChange={(e) => setTitle(e.target.value)} /></div>
          <div className="grid gap-2"><Label htmlFor="pd-dl-desc">{t("billing.description")}</Label><Input id="pd-dl-desc" maxLength={2000} value={description} onChange={(e) => setDescription(e.target.value)} /></div>
          <div className="grid gap-2">
            <Label htmlFor="pd-dl-file">{t("downloads.file")}</Label>
            <Input id="pd-dl-file" type="file" required accept={PRODUCT_DOWNLOAD_ACCEPT} onChange={(e) => setFile(e.target.files?.[0] ?? null)} />
            <p className="text-sm text-muted-foreground">{t("pdownloads.limits")}</p>
          </div>
          <DialogFooter><Button type="submit" disabled={up.isPending}>{t("pdownloads.upload")}</Button></DialogFooter>
        </form>
      </DialogContent>
    </Dialog>
  );
}

function AddLinkDialog({ productId, onDone }: { productId: string; onDone: () => void }) {
  const { t, tCode } = useI18n();
  const [open, setOpen] = useState(false);
  const [title, setTitle] = useState("");
  const [description, setDescription] = useState("");
  const [url, setUrl] = useState("");
  const [error, setError] = useState<string | null>(null);
  const save = useMutation({
    mutationFn: () => api(`/admin/catalog/products/${productId}/downloads/links`, {
      method: "POST",
      body: { title, description, url },
    }),
    onSuccess: () => {
      setOpen(false);
      setTitle("");
      setDescription("");
      setUrl("");
      setError(null);
      onDone();
    },
    onError: (e) => setError(e instanceof ApiError ? tCode(e.code) : t("error.internal")),
  });
  return (
    <Dialog open={open} onOpenChange={setOpen}>
      <DialogTrigger asChild>
        <Button size="sm" variant="outline"><LinkSimpleIcon aria-hidden />{t("pdownloads.add_link")}</Button>
      </DialogTrigger>
      <DialogContent>
        <DialogHeader><DialogTitle>{t("pdownloads.add_link")}</DialogTitle></DialogHeader>
        <form className="grid gap-4" onSubmit={(e) => { e.preventDefault(); save.mutate(); }}>
          <FormError message={error} />
          <div className="grid gap-2"><Label htmlFor="pd-link-title">{t("downloads.name")}</Label><Input id="pd-link-title" required maxLength={200} value={title} onChange={(e) => setTitle(e.target.value)} /></div>
          <div className="grid gap-2"><Label htmlFor="pd-link-desc">{t("billing.description")}</Label><Input id="pd-link-desc" maxLength={2000} value={description} onChange={(e) => setDescription(e.target.value)} /></div>
          <div className="grid gap-2"><Label htmlFor="pd-link-url">{t("pdownloads.url")}</Label><Input id="pd-link-url" required type="url" maxLength={2000} placeholder="https://" value={url} onChange={(e) => setUrl(e.target.value)} /></div>
          <DialogFooter><Button type="submit" disabled={save.isPending}>{t("common.save")}</Button></DialogFooter>
        </form>
      </DialogContent>
    </Dialog>
  );
}
