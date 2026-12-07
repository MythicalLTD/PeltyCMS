import { describe, expect, it } from "vitest";
import { formatUptime, formatUsageBytes, usagePercent, usageRows, usageTone } from "./moduleUsage";

describe("moduleUsage", () => {
  it("formats bytes and uptime", () => {
    expect(formatUsageBytes(512)).toBe("512 B");
    expect(formatUsageBytes(1536)).toBe("1.5 KB");
    expect(formatUsageBytes(5 * 1024 ** 3)).toBe("5.0 GB");
    expect(formatUsageBytes(2 * 1024 ** 4)).toBe("2.0 TB");
    expect(formatUptime(45)).toBe("45s");
    expect(formatUptime(125)).toBe("2m 5s");
    expect(formatUptime(3700)).toBe("1h 1m");
    expect(formatUptime(90000)).toBe("1d 1h");
  });

  it("computes percent and tone", () => {
    expect(usagePercent(50, 100)).toBe(50);
    expect(usagePercent(1, 0)).toBe(0);
    expect(usageTone(50)).toBe("ok");
    expect(usageTone(80)).toBe("warn");
    expect(usageTone(95)).toBe("critical");
  });

  it("pairs Proxmox mem/disk into gauges and formats live cpu", () => {
    const rows = usageRows({
      status: "running",
      cpu: 0.25,
      mem: 512 * 1024 * 1024,
      maxmem: 1024 * 1024 * 1024,
      disk: 5 * 1024 ** 3,
      maxdisk: 20 * 1024 ** 3,
      uptime: 3700,
      netin: 2048,
    });
    expect(rows[0]).toEqual({ kind: "status", key: "status", value: "running" });
    const mem = rows.find((r) => r.kind === "gauge" && r.key === "mem");
    expect(mem).toMatchObject({ kind: "gauge", percent: 50, displayUsed: "512.0 MB", displayLimit: "1.0 GB" });
    const disk = rows.find((r) => r.kind === "gauge" && r.key === "disk");
    expect(disk).toMatchObject({ kind: "gauge", percent: 25, displayUsed: "5.0 GB", displayLimit: "20.0 GB" });
    const cpu = rows.find((r) => r.kind === "gauge" && r.key === "cpu");
    expect(cpu).toMatchObject({ kind: "gauge", percent: 25, displayUsed: "25%", displayLimit: "100%" });
    expect(rows.find((r) => r.kind === "scalar" && r.key === "uptime")).toMatchObject({ display: "1h 1m" });
    expect(rows.find((r) => r.kind === "scalar" && r.key === "netin")).toMatchObject({ display: "2.0 KB" });
  });

  it("keeps Pterodactyl plan limits as scalars", () => {
    const rows = usageRows({
      memory_mb: 2048,
      disk_mb: 1000,
      cpu_percent: 100,
      backups: 3,
    });
    expect(rows.find((r) => r.key === "memory_mb")).toMatchObject({ kind: "scalar", display: "2.0 GB" });
    expect(rows.find((r) => r.key === "disk_mb")).toMatchObject({ kind: "scalar", display: "1000.0 MB" });
    expect(rows.find((r) => r.key === "cpu_percent")).toMatchObject({ kind: "scalar", display: "100%" });
    expect(rows.find((r) => r.key === "backups")).toMatchObject({ kind: "scalar", display: "3" });
  });

  it("turns nested used/limit objects into gauges and flattens the rest", () => {
    const rows = usageRows({
      bandwidth: { used: 12.5, limit: 100, unit: "GB" },
      bw: { gb: "3.25" },
      ipv4: "1.2.3.4",
    });
    expect(rows.find((r) => r.key === "bandwidth")).toMatchObject({
      kind: "gauge",
      percent: 13,
      displayUsed: "12.5 GB",
      displayLimit: "100 GB",
    });
    expect(rows.find((r) => r.key === "bw.gb")).toMatchObject({ kind: "scalar", display: "3.25" });
    expect(rows.find((r) => r.key === "ipv4")).toMatchObject({ kind: "scalar", display: "1.2.3.4" });
  });

  it("returns empty for nullish usage", () => {
    expect(usageRows(null)).toEqual([]);
    expect(usageRows(undefined)).toEqual([]);
    expect(usageRows({})).toEqual([]);
  });
});
