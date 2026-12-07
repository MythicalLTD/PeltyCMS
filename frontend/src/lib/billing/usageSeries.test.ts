import { describe, expect, it } from "vitest";
import { chartMetricKeys, seriesChartRows, seriesHasPoints, type UsageSeriesResponse } from "./usageSeries";

const sample: UsageSeriesResponse = {
  days: 7,
  step: "hour",
  metrics: [
    { key: "cpu", name: "CPU", unit: "%", aggregate: "max" },
    { key: "bw", name: "Bandwidth", unit: "GB", aggregate: "sum" },
    { key: "idle", name: "Idle", unit: "h", aggregate: "sum" },
  ],
  series: [
    { at: "2025-01-01T00:00:00Z", bw: "1.5", cpu: "0.25" },
    { at: "2025-01-01T01:00:00Z", bw: "2", cpu: "0.5" },
  ],
};

describe("usageSeries", () => {
  it("ranks chart keys", () => {
    expect(chartMetricKeys(sample.metrics)).toEqual(["bw", "cpu", "idle"]);
    expect(chartMetricKeys(sample.metrics, 2)).toEqual(["bw", "cpu"]);
  });

  it("builds numeric chart rows", () => {
    const keys = chartMetricKeys(sample.metrics, 2);
    expect(seriesChartRows(sample, keys)).toEqual([
      { at: "2025-01-01T00:00:00Z", bw: 1.5, cpu: 0.25 },
      { at: "2025-01-01T01:00:00Z", bw: 2, cpu: 0.5 },
    ]);
  });

  it("detects empty series", () => {
    expect(seriesHasPoints(sample, ["bw"])).toBe(true);
    expect(seriesHasPoints({ ...sample, series: [] }, ["bw"])).toBe(false);
    expect(seriesHasPoints(sample, [])).toBe(false);
  });
});