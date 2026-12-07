import { Link, useParams } from "react-router";
import { PluginSlot } from "@/components/plugin-ui/PluginSlot";
import { useQuery } from "@tanstack/react-query";
import { ArrowLeftIcon, DownloadSimpleIcon, HardDrivesIcon, LinkSimpleIcon } from "@phosphor-icons/react";
import { PageHeader } from "@/components/PageHeader";
import { PageSkeleton } from "@/components/PageSkeleton";
import { StatusBadge } from "@/components/StatusBadge";
import { RenewNowButton } from "@/components/billing/RenewNowButton";
import { Button } from "@/components/ui/button";
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "@/components/ui/card";
import { isUuid } from "@/lib/ids";
import { api } from "@/lib/api";
import { formatDate, formatMoney, type Service } from "@/lib/billing/billing";
import { useI18n } from "@/lib/i18n";
import { fileSize } from "@/lib/p2";
import type { ProductDownload } from "@/lib/productDownloads";
import { ServiceManageDialog } from "./ServiceManage";
import { ServiceModuleCard, ServiceModuleDialog } from "./ServiceModule";
import { ServiceSsoButton } from "./ServiceSso";
import { ServiceUsageDialog } from "@/pages/admin/billing/Usage";
import { Replaceable } from "@/components/plugin-ui/AddonSlots";
import { SslProductBadge, useClientSslProducts } from "@/components/domains/SslStatus";

interface ServiceDetail extends Service {
  addons?: { id: string; name: string; status: string; recurring_amount: string; cycle?: string }[];
}

export function ClientServicePage() {
  const { id = "" } = useParams();
  const { t, tCode, lang } = useI18n();
  const ok = isUuid(id);
  const { data, isError } = useQuery({
    queryKey: ["client", "service", id],
    queryFn: () => api<ServiceDetail>(`/client/services/${id}`),
    enabled: ok,
    retry: false,
  });
  const downloads = useQuery({
    queryKey: ["client", "service", id, "downloads"],
    queryFn: () => api<{ items: ProductDownload[] }>(`/client/services/${id}/downloads`),
    enabled: ok && data?.status === "active",
    retry: false,
  });
  if (!ok || isError) return <p className="text-sm text-muted-foreground">{t("common.not_found")}</p>;
  if (!data) return <PageSkeleton />;
  const sslProducts = useClientSslProducts();
  const cert = sslProducts.get(data.id);
  const addons = data.addons ?? [];
  const downloadItems = downloads.data?.items ?? [];
  return (
    <div className="flex flex-col gap-4">
      <div>
        <Button asChild variant="ghost" size="sm">
          <Link to="/services"><ArrowLeftIcon aria-hidden />{t("billing.services")}</Link>
        </Button>
      </div>
      <PageHeader
        title={data.product_name}
        description={
          <span className="flex flex-wrap items-center gap-2">
            <StatusBadge status={data.status} />
            <span>{tCode(`cycle.${data.cycle}`)}</span>
            <span className="tabular-nums">{formatMoney(data.recurring_amount, data.currency, lang)}</span>
          </span>
        }
        actions={
          <div className="flex flex-wrap gap-1">
            <ServiceSsoButton service={data} />
            <ServiceModuleDialog service={data} />
            <ServiceUsageDialog service={data} />
            <ServiceManageDialog service={data} />
            <RenewNowButton service={data} />
          </div>
        }
      />
      <Replaceable section="service-detail" ctx={{ service_id: data.id, status: data.status }}>
        <div className="grid gap-4 lg:grid-cols-2">
          <Card>
            <CardHeader>
              <CardTitle className="flex items-center gap-2"><HardDrivesIcon aria-hidden />{t("service.overview")}</CardTitle>
              <CardDescription>{t("service.overview_hint")}</CardDescription>
            </CardHeader>
            <CardContent>
              <dl className="grid grid-cols-1 gap-3 text-sm sm:grid-cols-2">
                <div><dt className="text-muted-foreground">{t("billing.status")}</dt><dd><StatusBadge status={data.status} /></dd></div>
                <div><dt className="text-muted-foreground">{t("billing.cycle")}</dt><dd>{tCode(`cycle.${data.cycle}`)}</dd></div>
                <div><dt className="text-muted-foreground">{t("billing.amount")}</dt><dd className="tabular-nums">{formatMoney(data.recurring_amount, data.currency, lang)}</dd></div>
                <div><dt className="text-muted-foreground">{t("billing.next_due")}</dt><dd>{formatDate(data.next_due_date, lang)}</dd></div>
                <div><dt className="text-muted-foreground">{t("service.created")}</dt><dd>{formatDate(data.created_at, lang)}</dd></div>
                {cert ? (
                  <>
                    <div><dt className="text-muted-foreground">{t("ssl.product.cert")}</dt><dd><SslProductBadge product={cert} /></dd></div>
                    <div><dt className="text-muted-foreground">{t("ssl.expires")}</dt><dd>{formatDate(cert.valid_until, lang)}</dd></div>
                  </>
                ) : null}
                {data.suspend_reason ? (
                  <div className="sm:col-span-2"><dt className="text-muted-foreground">{t("service.suspend_reason")}</dt><dd>{data.suspend_reason}</dd></div>
                ) : null}
              </dl>
            </CardContent>
          </Card>
          <Card>
            <CardHeader>
              <CardTitle>{t("service.addons")}</CardTitle>
              <CardDescription>{t("service.addons_hint")}</CardDescription>
            </CardHeader>
            <CardContent>
              {addons.length === 0 ? (
                <p className="text-sm text-muted-foreground">{t("service.addons_empty")}</p>
              ) : (
                <ul className="grid gap-2">
                  {addons.map((a) => (
                    <li key={a.id} className="flex flex-wrap items-center justify-between gap-2 rounded-md border px-3 py-2 text-sm">
                      <span className="min-w-0 truncate font-medium">{a.name}</span>
                      <span className="flex items-center gap-2">
                        <StatusBadge status={a.status} />
                        <span className="tabular-nums">{formatMoney(a.recurring_amount, data.currency, lang)}</span>
                      </span>
                    </li>
                  ))}
                </ul>
              )}
            </CardContent>
          </Card>
          <div className="lg:col-span-2"><ServiceModuleCard service={data} /></div>
          {data.status === "active" && (
            <Card className="lg:col-span-2">
              <CardHeader>
                <CardTitle className="flex items-center gap-2"><DownloadSimpleIcon aria-hidden />{t("pdownloads.service_title")}</CardTitle>
                <CardDescription>{t("pdownloads.service_hint")}</CardDescription>
              </CardHeader>
              <CardContent>
                {downloads.isLoading ? (
                  <p className="text-sm text-muted-foreground">{t("common.loading")}</p>
                ) : downloadItems.length === 0 ? (
                  <p className="text-sm text-muted-foreground">{t("pdownloads.service_empty")}</p>
                ) : (
                  <ul className="grid gap-2">
                    {downloadItems.map((d) => (
                      <li key={d.id} className="flex flex-wrap items-center justify-between gap-2 rounded-md border px-3 py-2 text-sm">
                        <div className="min-w-0">
                          <p className="truncate font-medium">{d.title}</p>
                          {d.description ? <p className="truncate text-muted-foreground">{d.description}</p> : null}
                          {d.kind === "file" && d.size_bytes != null ? (
                            <p className="text-xs text-muted-foreground">{fileSize(d.size_bytes)}</p>
                          ) : null}
                        </div>
                        {d.kind === "link" ? (
                          <Button asChild size="sm" variant="outline">
                            <a href={`/api/v1/client/product-downloads/${d.id}`} target="_blank" rel="noreferrer">
                              <LinkSimpleIcon aria-hidden />{t("pdownloads.open_link")}
                            </a>
                          </Button>
                        ) : (
                          <Button asChild size="sm" variant="outline">
                            <a href={`/api/v1/client/product-downloads/${d.id}`} download={d.filename ?? undefined}>
                              <DownloadSimpleIcon aria-hidden />{t("downloads.download")}
                            </a>
                          </Button>
                        )}
                      </li>
                    ))}
                  </ul>
                )}
              </CardContent>
            </Card>
          )}
        </div>
      </Replaceable>
      <PluginSlot slot="client.service.detail" ctx={{ service_id: id }} />
    </div>
  );
}
