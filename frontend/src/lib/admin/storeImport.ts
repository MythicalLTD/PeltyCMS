export type StoreSource = "tebex" | "craftingstore";
export const STORE_SOURCES: StoreSource[] = ["tebex", "craftingstore"];
export type StoreMode = "api" | "file";

export interface StoreFound { categories: number; packages: number; commands: number; coupons: number; gift_cards: number; payments: number; customers: number }
export interface StoreCounts { created: number; skipped_existing: number }
export interface StoreReport { dry_run: boolean; source: string; entities: Record<string, StoreCounts>; warnings: string[] }
export interface StoreResult { found: StoreFound; report: StoreReport }

export interface StoreForm {
  source: StoreSource;
  mode: StoreMode;
  secret: string;
  publicToken: string;
  token: string;
  json: string;
  includePayments: boolean;
}

export const EMPTY_FORM: StoreForm = { source: "tebex", mode: "api", secret: "", publicToken: "", token: "", json: "", includePayments: true };

export const FOUND_KEYS = ["categories", "packages", "commands", "coupons", "gift_cards", "payments", "customers"] as const;

/** Report rows in the order a store owner reads them. */
export const ENTITY_ORDER = [
  "product_groups", "products", "product_prices", "product_images", "custom_fields", "game_commands",
  "coupons", "gift_cards", "customers", "users", "game_accounts", "invoices", "invoice_items", "payments", "currencies",
] as const;
export type StoreEntity = (typeof ENTITY_ORDER)[number];

export function isKnownEntity(k: string): k is StoreEntity {
  return (ENTITY_ORDER as readonly string[]).includes(k);
}

/** Known entities first (fixed order), then anything new the server reports. */
const rank = (k: string) => (isKnownEntity(k) ? ENTITY_ORDER.indexOf(k) : ENTITY_ORDER.length);

export function orderedEntities(entities: Record<string, StoreCounts>): [string, StoreCounts][] {
  return Object.entries(entities).toSorted(([a], [b]) => rank(a) - rank(b) || a.localeCompare(b));
}

/** Enough input to ask the server for a preview. */
export function canSubmit(f: StoreForm): boolean {
  if (f.mode === "file") return f.json.trim().length > 0;
  if (f.source === "tebex") return f.secret.trim().length > 0 || f.publicToken.trim().length > 0;
  return f.token.trim().length > 0;
}

/** Request body: only the fields that apply, keys trimmed. */
export function requestBody(f: StoreForm): Record<string, unknown> {
  const body: Record<string, unknown> = { source: f.source, include_payments: f.includePayments };
  if (f.mode === "file") body.json = f.json;
  else if (f.source === "tebex") {
    if (f.secret.trim()) body.secret = f.secret.trim();
    if (f.publicToken.trim()) body.public_token = f.publicToken.trim();
  } else body.token = f.token.trim();
  return body;
}

export function totals(entities: Record<string, StoreCounts>): StoreCounts {
  return Object.values(entities).reduce((a, c) => ({ created: a.created + c.created, skipped_existing: a.skipped_existing + c.skipped_existing }), { created: 0, skipped_existing: 0 });
}
