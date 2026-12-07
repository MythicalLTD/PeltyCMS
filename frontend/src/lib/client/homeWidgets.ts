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

/** Enabled widgets first (in order), then disabled ids in catalog order (admin editor). */
export function homeWidgetEditorOrder(configured: string[] | null | undefined): HomeWidgetId[] {
  const enabled = enabledHomeWidgets(configured);
  const on = new Set(enabled);
  return [...enabled, ...HOME_WIDGETS.filter((id) => !on.has(id))];
}

/** Toggle a panel on/off; at least one panel stays enabled. */
export function toggleHomeWidget(configured: string[], id: HomeWidgetId, on: boolean): HomeWidgetId[] {
  const current = enabledHomeWidgets(configured);
  if (on) return current.includes(id) ? current : [...current, id];
  const next = current.filter((w) => w !== id);
  return next.length > 0 ? next : [...HOME_WIDGETS];
}

/** Reorder enabled panels only. */
export function moveHomeWidget(list: HomeWidgetId[], id: HomeWidgetId, dir: -1 | 1): HomeWidgetId[] {
  const i = list.indexOf(id);
  if (i < 0) return list;
  const j = i + dir;
  if (j < 0 || j >= list.length) return list;
  const out = list.slice();
  [out[i], out[j]] = [out[j]!, out[i]!];
  return out;
}