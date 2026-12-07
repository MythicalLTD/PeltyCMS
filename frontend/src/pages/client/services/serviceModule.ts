/** Pure helpers for the client service module panel (WHMCS-style buttons). */

export interface ActionField {
  key: string;
  label: string;
  kind: string;
  required: boolean;
  choices: string[];
}

export interface ActionMeta {
  id: string;
  label: string;
  description: string;
  danger: boolean;
  fields: ActionField[];
}

export interface AreaTab {
  id: string;
  title: string;
  kind: string;
  view?: { type?: string; text?: string; children?: unknown[] } | null;
}

export interface ModulePanel {
  module: string | null;
  module_name?: string;
  status: string;
  actions: string[];
  action_meta?: ActionMeta[];
  tabs?: AreaTab[];
  usage: Record<string, unknown> | null;
  data: Record<string, unknown>;
  initial_password: string | null;
}

const DANGER_FALLBACK = [
  "stop",
  "shutdown",
  "reboot",
  "restart",
  "reissue",
  "reset_password",
  "renew",
  "terminate",
  "reinstall",
  "rebuild",
];

/** Build action meta from API payload or legacy action-id list. */
export function resolveActionMeta(
  panel: Pick<ModulePanel, "action_meta" | "actions">,
  passwordLabel: string,
): ActionMeta[] {
  if (panel.action_meta && panel.action_meta.length > 0) return panel.action_meta;
  return panel.actions.map((id) => ({
    id,
    label: id,
    description: "",
    danger: DANGER_FALLBACK.includes(id),
    fields: id.includes("password")
      ? [{ key: "password", label: passwordLabel, kind: "password", required: false, choices: [] }]
      : [],
  }));
}

/** Tabs from the API, or a WHMCS-like default set derived from panel contents. */
export function resolveTabs(
  panel: ModulePanel,
  titles: { overview: string; details: string; usage: string; actions: string },
): AreaTab[] {
  if (panel.tabs && panel.tabs.length > 0) return panel.tabs;
  const out: AreaTab[] = [{ id: "overview", title: titles.overview, kind: "overview" }];
  if (Object.keys(panel.data).length || panel.initial_password) {
    out.push({ id: "details", title: titles.details, kind: "data" });
  }
  if (panel.usage) out.push({ id: "usage", title: titles.usage, kind: "usage" });
  if (panel.actions.length) out.push({ id: "actions", title: titles.actions, kind: "actions" });
  return out;
}

/** Display label: prefer module/product label when it differs from the raw id. */
export function actionLabel(a: ActionMeta, fallback: (id: string) => string): string {
  return a.label && a.label !== a.id ? a.label : fallback(a.id);
}

/** True when every required field has a non-empty value. */
export function requiredFieldsReady(a: ActionMeta, form: Record<string, string> | undefined): boolean {
  return a.fields.every((f) => {
    if (!f.required) return true;
    const v = form?.[f.key]?.trim() ?? "";
    return v.length > 0;
  });
}

/** Split meta into instant buttons (no fields) vs forms (have inputs). */
export function partitionActions(meta: ActionMeta[]): { buttons: ActionMeta[]; forms: ActionMeta[] } {
  const buttons: ActionMeta[] = [];
  const forms: ActionMeta[] = [];
  for (const a of meta) {
    if (a.fields.length === 0) buttons.push(a);
    else forms.push(a);
  }
  return { buttons, forms };
}
