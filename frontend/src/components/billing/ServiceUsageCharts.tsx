import { useMemo, useState } from "react";
import { useQuery } from "@tanstack/react-query";
import { CartesianGrid, Line, LineChart, XAxis, YAxis } from "recharts";
import { ChartContainer, ChartLegend, ChartLegendContent, ChartTooltip, ChartTooltipContent, type ChartConfig } from "@/components/ui/chart";
import { SelectField } from "@/components/SelectField";
import { Skeleton } from "@/components/ui/skeleton";
import { api } from "@/lib/api";
import {
  chartMetricKeys,
  seriesChartRows,
  seriesHasPoints,
  type UsageSeriesResponse,
} from "@/lib/billing/usageSeries";
import { useI18n } from "@/lib/i18n";

const CHART_COLORS = ["var(--chart-1)", "var(--chart-2)", "var(--chart-3)", "var(--chart-4)"];

function axisLabel(step: string, at: string, lang: string): string {
  const d = new Date(at);
  if (step === "day") {
    return d.toLocaleDateString(lang, { month: "short", day: "numeric", timeZone: "UTC" });
  }
  return d.toLocaleString(lang, { month: "short", day: "numeric", hour: "2-digit", minute: "2-digit", timeZone: "UTC" });
}

/** Bandwidth/disk/CPU history charts from metered usage samples. */
export function ServiceUsageCharts({
  serviceId,
  admin,
  enabled = true,
  compact,
}: {
  serviceId: string;
  admin?: boolean;
  enabled?: boolean;
  compact?: boolean;
}) {
  const { t, lang } = useI18n();
  const [days, setDays] = useState("30");
  const base = `/${admin ? "admin" : "client"}/services/${serviceId}/usage/series`;
  const { data, isLoading, isError } = useQuery({
    queryKey: [admin ? "admin" : "client", "usage-series", serviceId, days],
    queryFn: () => api<UsageSeriesResponse>(`${base}?days=${days}`),
    enabled: enabled && !!serviceId,
  });

  const keys = useMemo(() => chartMetricKeys(data?.metrics ?? []), [data?.metrics]);
  const rows = useMemo(
    () => (data ? seriesChartRows(data, keys) : []),
    [data, keys],
  );
  const hasPoints = seriesHasPoints(data, keys);

  const config: ChartConfig = useMemo(() => {
    const c: ChartConfig = {};
    keys.forEach((k, i) => {
      const meta = data?.metrics.find((m) => m.key === k);
      c[k] = {
        label: meta?.name ?? k,
        color: CHART_COLORS[i % CHART_COLORS.length],
      };
    });
    return c;
  }, [data?.metrics, keys]);

  if (!enabled) return null;
  if (isLoading) return <Skeleton className={compact ? "h-40 w-full" : "h-64 w-full"} data-testid="usage-series-loading" />;
  if (isError) {
    return <p className="text-sm text-muted-foreground">{t("usage.graph_error")}</p>;
  }
  if (!hasPoints) {
    return <p className="text-sm text-muted-foreground" data-testid="usage-series-empty">{t("usage.graph_empty")}</p>;
  }

  return (
    <div className="grid gap-3" data-testid="usage-series-chart">
      <div className="flex flex-wrap items-end justify-between gap-2">
        <p className="text-sm font-medium">{t("usage.graph_title")}</p>
        <div className="w-36">
          <SelectField
            id={`usage-days-${serviceId}`}
            label={t("usage.graph_period")}
            value={days}
            onChange={setDays}
            options={["7", "30", "90"].map((n) => ({ value: n, label: t("usage.graph_last_days", { n }) }))}
          />
        </div>
      </div>
      <ChartContainer config={config} className={compact ? "aspect-auto h-48 w-full text-sm" : "aspect-auto h-64 w-full text-sm"}>
        <LineChart data={rows} margin={{ left: 0, right: 8 }}>
          <CartesianGrid vertical={false} />
          <XAxis
            dataKey="at"
            tickLine={false}
            axisLine={false}
            tickFormatter={(v) => axisLabel(data?.step ?? "hour", String(v), lang)}
            minTickGap={compact ? 32 : 24}
          />
          <YAxis allowDecimals tickLine={false} axisLine={false} width={40} />
          <ChartTooltip
            content={
              <ChartTooltipContent
                labelFormatter={(v) => axisLabel(data?.step ?? "hour", String(v), lang)}
              />
            }
          />
          <ChartLegend content={<ChartLegendContent />} />
          {keys.map((k) => (
            <Line key={k} dataKey={k} type="monotone" stroke={`var(--color-${k})`} strokeWidth={2} dot={false} connectNulls />
          ))}
        </LineChart>
      </ChartContainer>
    </div>
  );
}