export type AttributionMode = "first_click" | "last_click";

export interface AffiliateAttributionSettings {
  cookie_days: number;
  mode: AttributionMode;
}

export const DEFAULT_AFFILIATE_ATTRIBUTION: AffiliateAttributionSettings = {
  cookie_days: 90,
  mode: "last_click",
};

/** Cookie Max-Age in seconds for the configured lifetime. */
export function cookieMaxAgeSecs(days: number): number {
  return Math.max(0, Math.trunc(days)) * 86_400;
}

export function normalizeAttribution(
  raw: Partial<AffiliateAttributionSettings> | null | undefined,
): AffiliateAttributionSettings {
  const cookie_days = Number(raw?.cookie_days);
  const mode = raw?.mode === "first_click" ? "first_click" : "last_click";
  return {
    cookie_days: Number.isFinite(cookie_days) ? cookie_days : DEFAULT_AFFILIATE_ATTRIBUTION.cookie_days,
    mode,
  };
}
