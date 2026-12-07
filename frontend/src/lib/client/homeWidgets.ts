/** Site-configurable client home panels (WHMCS-style dashboard widgets). */
export const HOME_WIDGETS = ["services", "invoices", "tickets", "domains", "announcements", "kb"] as const;
export type HomeWidgetId = (typeof HOME_WIDGETS)[number];

/** Empty/missing/unknown-only config → all panels; otherwise known ids in configured order. */
export function enabledHomeWidgets(configured: string[] | null | undefined): HomeWidgetId[] {
  const known = new Set<string>(HOME_WIDGETS);
  const picked = (configured ?? []).filter((id): id is HomeWidgetId => known.has(id));
  return picked.length === 0 ? [...HOME_WIDGETS] : picked;
}

export function homeWidgetOn(enabled: readonly HomeWidgetId[], id: HomeWidgetId): boolean {
  return enabled.includes(id);
}
