/** Normalize module `usage` JSON into gauge / scalar rows for client + admin panels. */

export type UsageGauge = {
  kind: "gauge";
  key: string;
  used: number;
  limit: number;
  percent: number;
  displayUsed: string;
  displayLimit: string;
};
export type UsageScalar = { kind: "scalar"; key: string; display: string };
export type UsageStatus = { kind: "status"; key: string; value: string };
export type UsageRow = UsageGauge | UsageScalar | UsageStatus;

/** Top-level used/limit pairs modules commonly emit (Proxmox mem/maxmem, disk/maxdisk). */
const PAIRS: [string, string, string][] = [
  ["mem", "maxmem", "mem"],
  ["disk", "maxdisk", "disk"],
  ["used", "limit", "used"],
  ["used", "max", "used"],
  ["current", "limit", "current"],
  ["current", "max", "current"],
];

const BYTE_KEYS = new Set([
  "mem",
  "maxmem",
  "disk",
  "maxdisk",
  "netin",
  "netout",
  "traffic_in",
  "traffic_out",
  "bytes",
]);

const MB_KEYS = new Set(["memory_mb", "disk_mb", "ram_mb", "swap_mb"]);

function asNum(v: unknown): number | null {
  if (typeof v === "number" && Number.isFinite(v)) return v;
  if (typeof v === "string" && v.trim() !== "") {
    const n = Number(v);
    return Number.isFinite(n) ? n : null;
  }
  return null;
}

/** Byte sizes with TB; mirrors adminOps.formatBytes but keeps TB for VPS disks. */
export function formatUsageBytes(n: number): string {
  const u = ["B", "KB", "MB", "GB", "TB"];
  let v = Math.max(0, n);
  let i = 0;
  while (v >= 1024 && i < u.length - 1) {
    v /= 1024;
    i++;
  }
  return `${i === 0 ? Math.round(v) : v.toFixed(1)} ${u[i]}`;
}

/** Whole seconds → compact uptime (e.g. `3d 4h`, `12m 5s`). */
export function formatUptime(seconds: number): string {
  const s = Math.max(0, Math.floor(seconds));
  const d = Math.floor(s / 86400);
  const h = Math.floor((s % 86400) / 3600);
  const m = Math.floor((s % 3600) / 60);
  const r = s % 60;
  if (d > 0) return `${d}d ${h}h`;
  if (h > 0) return `${h}h ${m}m`;
  if (m > 0) return `${m}m ${r}s`;
  return `${r}s`;
}

function formatValue(key: string, n: number): string {
  if (BYTE_KEYS.has(key) || key.endsWith("_bytes")) return formatUsageBytes(n);
  if (MB_KEYS.has(key)) return formatUsageBytes(n * 1024 * 1024);
  if (key === "cpu" || key === "cpu_percent" || key.endsWith("_percent")) {
    const pct = key === "cpu" && n >= 0 && n <= 1.5 ? n * 100 : n;
    return `${trimNum(pct)}%`;
  }
  if (key === "uptime") return formatUptime(n);
  return trimNum(n);
}

function trimNum(n: number): string {
  if (Number.isInteger(n)) return String(n);
  const t = n.toFixed(2).replace(/\.?0+$/, "");
  return t || "0";
}

export function usagePercent(used: number, limit: number): number {
  if (!(limit > 0) || !Number.isFinite(used) || !Number.isFinite(limit)) return 0;
  return Math.max(0, Math.min(100, Math.round((used / limit) * 100)));
}

/** Tone for fill bars: warn ≥80%, critical ≥95%. */
export function usageTone(percent: number): "ok" | "warn" | "critical" {
  if (percent >= 95) return "critical";
  if (percent >= 80) return "warn";
  return "ok";
}

function gauge(key: string, used: number, limit: number, fmtKey = key): UsageGauge {
  return {
    kind: "gauge",
    key,
    used,
    limit,
    percent: usagePercent(used, limit),
    displayUsed: formatValue(fmtKey, used),
    displayLimit: formatValue(fmtKey, limit),
  };
}

function nestedGauge(key: string, obj: Record<string, unknown>): UsageGauge | null {
  const used = asNum(obj.used ?? obj.current ?? obj.value ?? obj.usage);
  const limit = asNum(obj.limit ?? obj.max ?? obj.total ?? obj.quota);
  if (used === null || limit === null || limit <= 0) return null;
  const pct = asNum(obj.percent ?? obj.pct);
  const g = gauge(key, used, limit);
  if (pct !== null) g.percent = Math.max(0, Math.min(100, Math.round(pct <= 1.5 && pct >= 0 ? pct * 100 : pct)));
  if (typeof obj.unit === "string" && obj.unit) {
    g.displayUsed = `${trimNum(used)} ${obj.unit}`;
    g.displayLimit = `${trimNum(limit)} ${obj.unit}`;
  }
  return g;
}

function flattenScalars(prefix: string, obj: Record<string, unknown>, out: UsageRow[], skip: Set<string>) {
  for (const [k, v] of Object.entries(obj)) {
    if (skip.has(k)) continue;
    const key = prefix ? `${prefix}.${k}` : k;
    const n = asNum(v);
    if (n !== null) {
      out.push({ kind: "scalar", key, display: formatValue(k, n) });
      continue;
    }
    if (typeof v === "boolean" || (typeof v === "string" && v)) {
      out.push({ kind: "scalar", key, display: String(v) });
    }
  }
}

/** Build display rows from a module usage object; pairs become progress gauges. */
export function usageRows(usage: Record<string, unknown> | null | undefined): UsageRow[] {
  if (!usage || typeof usage !== "object") return [];
  const consumed = new Set<string>();
  const gauges: UsageRow[] = [];
  const statuses: UsageRow[] = [];
  const scalars: UsageRow[] = [];

  for (const [usedKey, limitKey, outKey] of PAIRS) {
    if (consumed.has(usedKey) || consumed.has(limitKey)) continue;
    const used = asNum(usage[usedKey]);
    const limit = asNum(usage[limitKey]);
    if (used === null || limit === null || limit <= 0) continue;
    gauges.push(gauge(outKey, used, limit, outKey));
    consumed.add(usedKey);
    consumed.add(limitKey);
  }

  // Live CPU fraction (Proxmox 0–1) as a 0–100% gauge.
  if (!consumed.has("cpu")) {
    const cpu = asNum(usage.cpu);
    if (cpu !== null && cpu >= 0 && cpu <= 1.5) {
      gauges.push({
        kind: "gauge",
        key: "cpu",
        used: cpu * 100,
        limit: 100,
        percent: usagePercent(cpu * 100, 100),
        displayUsed: `${trimNum(cpu * 100)}%`,
        displayLimit: "100%",
      });
      consumed.add("cpu");
    }
  }

  for (const [k, v] of Object.entries(usage)) {
    if (consumed.has(k)) continue;
    if (v !== null && typeof v === "object" && !Array.isArray(v)) {
      const obj = v as Record<string, unknown>;
      const g = nestedGauge(k, obj);
      if (g) {
        gauges.push(g);
        consumed.add(k);
        continue;
      }
      flattenScalars(k, obj, scalars, new Set());
      consumed.add(k);
      continue;
    }
    if (k === "status" && (typeof v === "string" || typeof v === "boolean")) {
      statuses.push({ kind: "status", key: "status", value: String(v) });
      consumed.add(k);
      continue;
    }
    const n = asNum(v);
    if (n !== null) {
      scalars.push({ kind: "scalar", key: k, display: formatValue(k, n) });
      consumed.add(k);
      continue;
    }
    if (typeof v === "boolean" || (typeof v === "string" && v)) {
      scalars.push({ kind: "scalar", key: k, display: String(v) });
      consumed.add(k);
    }
  }

  return [...statuses, ...gauges, ...scalars];
}
