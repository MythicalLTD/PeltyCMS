import { Link } from "react-router";
import { useQuery } from "@tanstack/react-query";
import { LockKeyIcon } from "@phosphor-icons/react";
import { PageHeader } from "@/components/PageHeader";
import { ResponsiveTable } from "@/components/ResponsiveTable";
import { SslBadge, SslProductBadge, type SslCheck } from "@/components/domains/SslStatus";
import { type SslProduct } from "@/components/domains/sslProducts";
import { Tabs, TabsContent, TabsList, TabsTrigger } from "@/components/ui/tabs";
import { api } from "@/lib/api";
import { formatDate } from "@/lib/format";
import { useI18n } from "@/lib/i18n";

/** Client SSL: domain TLS checks and purchased certificate products. */
export function ClientSslPage() {
  const { t, lang } = useI18n();
  const domains = useQuery({ queryKey: ["client", "ssl"], queryFn: () => api<{ items: SslCheck[] }>("/client/ssl") });
  const products = useQuery({ queryKey: ["client", "ssl", "products"], queryFn: () => api<{ items: SslProduct[] }>("/client/ssl/products") });
  return (
    <div className="flex flex-col gap-4">
      <PageHeader title={t("ssl.title")} description={t("ssl.client_hint")} />
      <Tabs defaultValue="domains">
        <TabsList>
          <TabsTrigger value="domains">{t("ssl.tab.domains")}</TabsTrigger>
          <TabsTrigger value="products">{t("ssl.tab.products")}</TabsTrigger>
        </TabsList>
        <TabsContent value="domains">
          <ResponsiveTable<SslCheck>
            rows={domains.data?.items}
            rowKey={(x) => x.domain_id}
            loading={domains.isLoading}
            emptyIcon={LockKeyIcon}
            emptyTitle={t("ssl.empty")}
            columns={[
              { header: t("domains.name"), primary: true, cell: (x) => <Link className="font-medium break-all hover:underline" to={`/domains/${x.domain_id}`}>{x.domain}</Link> },
              { header: t("billing.status"), cell: (x) => <SslBadge check={x} /> },
              { header: t("ssl.expires"), cell: (x) => (x.expires_at ? formatDate(x.expires_at, lang) : "-") },
              { header: t("ssl.issuer"), cell: (x) => <span className="text-sm text-muted-foreground break-all">{x.issuer || x.error || "-"}</span> },
              { header: t("ssl.checked_at"), cell: (x) => formatDate(x.checked_at, lang) },
            ]}
          />
        </TabsContent>
        <TabsContent value="products">
          <p className="mb-3 text-sm text-muted-foreground">{t("ssl.product.client_hint")}</p>
          <ResponsiveTable<SslProduct>
            rows={products.data?.items}
            rowKey={(x) => x.service_id}
            loading={products.isLoading}
            emptyIcon={LockKeyIcon}
            emptyTitle={t("ssl.product.empty")}
            columns={[
              { header: t("billing.product"), primary: true, cell: (x) => <Link className="font-medium hover:underline" to={`/services/${x.service_id}`}>{x.product_name}</Link> },
              { header: t("domains.name"), cell: (x) => <span className="break-all">{x.domain || "-"}</span> },
              { header: t("billing.status"), cell: (x) => <SslProductBadge product={x} /> },
              { header: t("ssl.expires"), cell: (x) => formatDate(x.valid_until, lang) },
            ]}
          />
        </TabsContent>
      </Tabs>
    </div>
  );
}