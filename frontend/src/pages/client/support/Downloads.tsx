import { Link } from "react-router";
import { DownloadSimpleIcon, FolderOpenIcon, LinkSimpleIcon } from "@phosphor-icons/react";
import { useQuery } from "@tanstack/react-query";
import { ListPage } from "@/components/ListPage";
import { Button } from "@/components/ui/button";
import { api } from "@/lib/api";
import { formatDate } from "@/lib/billing/billing";
import { fileSize, type Download } from "@/lib/p2";
import type { ProductDownload } from "@/lib/productDownloads";
import { useI18n } from "@/lib/i18n";

interface ServiceRow { id: string; status: string }

type Row =
  | { source: "download"; item: Download }
  | { source: "product"; item: ProductDownload };

export function ClientDownloadsPage() {
  const { t, lang } = useI18n();
  const downloads = useQuery({ queryKey: ["client", "downloads"], queryFn: () => api<{ items: Download[] }>("/client/downloads") });
  const productDownloads = useQuery({
    queryKey: ["client", "product-downloads"],
    queryFn: () => api<{ items: ProductDownload[] }>("/client/product-downloads"),
  });
  const services = useQuery({
    queryKey: ["client", "services", "downloads-gate"],
    queryFn: () => api<{ items: ServiceRow[] }>("/client/services?per_page=100"),
    enabled: !!downloads.data && !!productDownloads.data
      && (downloads.data.items?.length ?? 0) === 0
      && (productDownloads.data.items?.length ?? 0) === 0,
  });
  const rows: Row[] = [
    ...(downloads.data?.items ?? []).map((item) => ({ source: "download" as const, item })),
    ...(productDownloads.data?.items ?? []).map((item) => ({ source: "product" as const, item })),
  ];
  const empty = !downloads.isLoading && !productDownloads.isLoading && rows.length === 0;
  const hasActive = (services.data?.items ?? []).some((s) => s.status === "active");
  const gated = empty && services.isSuccess && !hasActive;
  return (
    <ListPage<Row>
      title={t("downloads.title")}
      description={t("downloads.hint")}
      rows={rows}
      rowKey={(r) => `${r.source}:${r.item.id}`}
      loading={downloads.isLoading || productDownloads.isLoading}
      emptyIcon={FolderOpenIcon}
      emptyTitle={gated ? t("downloads.no_service") : t("downloads.empty_gated")}
      emptyDescription={gated ? undefined : t("downloads.empty_gated_hint")}
      actions={gated ? <Button asChild size="sm" variant="outline"><Link to="/services">{t("downloads.browse_services")}</Link></Button> : undefined}
      columns={[
        {
          header: t("downloads.file"),
          primary: true,
          cell: (r) => (
            <div>
              <p className="font-medium">{r.item.title}</p>
              {r.item.description && <p className="text-sm text-muted-foreground">{r.item.description}</p>}
            </div>
          ),
        },
        {
          header: t("downloads.size"),
          cell: (r) => {
            if (r.source === "download") return fileSize(r.item.size_bytes);
            if (r.item.kind === "link") return t("pdownloads.link");
            return r.item.size_bytes != null ? fileSize(r.item.size_bytes) : "—";
          },
        },
        { header: t("affiliate.date"), cell: (r) => formatDate(r.item.created_at, lang) },
        {
          header: "",
          cell: (r) => {
            if (r.source === "download") {
              return (
                <Button asChild size="sm" variant="outline">
                  <a href={`/api/v1/client/downloads/${r.item.id}`} download={r.item.filename}>
                    <DownloadSimpleIcon aria-hidden />{t("downloads.download")}
                  </a>
                </Button>
              );
            }
            if (r.item.kind === "link") {
              return (
                <Button asChild size="sm" variant="outline">
                  <a href={`/api/v1/client/product-downloads/${r.item.id}`} target="_blank" rel="noreferrer">
                    <LinkSimpleIcon aria-hidden />{t("pdownloads.open_link")}
                  </a>
                </Button>
              );
            }
            return (
              <Button asChild size="sm" variant="outline">
                <a href={`/api/v1/client/product-downloads/${r.item.id}`} download={r.item.filename ?? undefined}>
                  <DownloadSimpleIcon aria-hidden />{t("downloads.download")}
                </a>
              </Button>
            );
          },
        },
      ]}
    />
  );
}
