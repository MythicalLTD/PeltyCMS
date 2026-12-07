import type { TranslationKey } from "@/lib/i18n-core";

/** Surviving customer shown in the admin merge preview. */
export interface MergeTarget {
  id: string;
  email: string;
  first_name: string;
  last_name: string;
  organization: string;
}

/** Count bucket returned by GET /admin/customers/:id/merge-preview. */
export interface MergeMove {
  key: string;
  count: number;
}

export interface MergePreview {
  from: string;
  into: MergeTarget;
  moves: MergeMove[];
  total: number;
}

/** Display name for the surviving client in the merge dialog. */
export function mergeTargetLabel(c: Pick<MergeTarget, "email" | "organization" | "first_name" | "last_name">): string {
  const name = c.organization?.trim() || `${c.first_name ?? ""} ${c.last_name ?? ""}`.trim();
  return name ? `${name} · ${c.email}` : c.email;
}

const MOVE_KEYS = [
  "services", "domains", "invoices", "orders", "quotes", "payments", "credit",
  "tickets", "chats", "notes", "contacts", "other",
] as const;
type MoveKey = (typeof MOVE_KEYS)[number];

/** i18n key for a merge-preview bucket; unknown keys fall back to "other". */
export function mergeMoveLabelKey(key: string): TranslationKey {
  const bucket: MoveKey = (MOVE_KEYS as readonly string[]).includes(key) ? (key as MoveKey) : "other";
  return `client_actions.merge_move.${bucket}`;
}

/** Lines ready for the preview list (non-zero buckets only). */
export function mergePreviewLines(
  moves: MergeMove[],
  translate: (key: TranslationKey, vars?: Record<string, string | number>) => string,
): string[] {
  return moves
    .filter((m) => m.count > 0)
    .map((m) => translate(mergeMoveLabelKey(m.key), { count: m.count }));
}
