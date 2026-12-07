/** Shape usage `/usage/series` payloads for chart components. */

export interface UsageSeriesMetric {
  key: string;
  name: string;
  unit: string;
  aggregate: string;
}

export interface UsageSeriesResponse {
  days: number;
  step: string;
  metrics: UsageSeriesMetric[];
  series: Record<string, string>[];
}

/** Prefer bandwidth/disk/cpu-style metrics when multiple series exist. */
const PREFERRED = [
  "bandwidth_gb",
  "bw",
  "traffic",
  "disk_gb",
  "disk",
  "disk_mb",
  "cpu",
  "cpu_percent",
  "memory_gb",
  "mem",
];

export function chartMetricKeys(metrics: UsageSeriesMetric[], max = 4): string[] {
  const keys = metrics.map((m) => m.key);
  const ranked = [
    ...PREFERRED.filter((k) => keys.includes(k)),
    ...keys.filter((k) => !PREFERRED.includes(k)),
  ];
  return ranked.slice(0, max);
}

export function seriesChartRows(
  data: UsageSeriesResponse,
  keys: string[],
): { at: string; [metric: string]: string | number }[] {
  return data.series.map((row) => {
    const out: { at: string; [metric: string]: string | number } = { at: row.at ?? "" };
    for (const k of keys) {
      const raw = row[k];
      if (raw === undefined || raw === "") continue;
      const n = Number(raw);
      out[k] = Number.isFinite(n) ? n : raw;
    }
    return out;
  });
}

export function seriesHasPoints(data: UsageSeriesResponse | undefined, keys: string[]): boolean {
  if (!data || keys.length === 0) return false;
  return data.series.some((row) => keys.some((k) => row[k] !== undefined && row[k] !== ""));
}